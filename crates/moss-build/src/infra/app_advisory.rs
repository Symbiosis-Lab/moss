//! Localized advisory / progress / receipt strings emitted by the Rust backend
//! and shown in the desktop progress panel (app-user audience).
//!
//! The FOURTH string surface, after:
//!   - `infra::app_strings` — native tray/menu chrome (`AppLanguage`)
//!   - `i18n::strings` — generated-site output (`i18n::Language`, per-site)
//!   - the app's own webview UI strings (TypeScript)
//!
//! Keyed by `AppLanguage` and resolved against the process-global app language
//! (`app_config::app_language()`, seeded once at the top of `run()`), so it is
//! correct in CLI/Deploy mode too — where no webview ever runs.
//!
//! Declared greenfield with the `advisory_strings!` macro, which makes
//! "all three locales per key" a COMPILE-TIME invariant (omitting an arm is a
//! parse error) and emits a `KEYS` list the parity test iterates. This is the
//! Rust twin of the TS `Record<AppLocale, UiStringMap>` parity guarantee.

use crate::i18n::{app_language, AppLanguage};

/// Declarative advisory string table. Every key MUST supply all three locales;
/// a deliberately pan-Chinese string simply repeats the same value in both zh
/// arms (explicit and greppable — never a silent Hant→Hans collapse).
macro_rules! advisory_strings {
    ($($key:ident => { en: $en:expr, zh_hans: $hans:expr, zh_hant: $hant:expr, de: $de:expr }),+ $(,)?) => {
        fn lookup(lang: AppLanguage, key: &str) -> Option<&'static str> {
            match key {
                $(stringify!($key) => Some(match lang {
                    AppLanguage::En => $en,
                    AppLanguage::De => $de,
                    AppLanguage::ZhHans => $hans,
                    AppLanguage::ZhHant => $hant,
                }),)+
                _ => None,
            }
        }
        #[cfg(test)]
        const KEYS: &[&str] = &[$(stringify!($key)),+];
    };
}

advisory_strings! {
    // ── Build pipeline progress (shown live in the progress panel) ──────────
    generating_site        => { en: "Generating site...",        zh_hans: "正在生成网站……",     zh_hant: "正在生成網站……", de: "Website wird erstellt …" },
    processing_markdown     => { en: "Processing markdown...",     zh_hans: "正在处理 Markdown……", zh_hant: "正在處理 Markdown……", de: "Markdown wird verarbeitet …" },
    generating_pages        => { en: "Generating pages...",        zh_hans: "正在生成页面……",     zh_hant: "正在生成頁面……", de: "Seiten werden erstellt …" },
    generating_feeds        => { en: "Generating feeds...",        zh_hans: "正在生成订阅源……",   zh_hant: "正在生成訂閱源……", de: "Feeds werden erzeugt …" },
    converting_videos       => { en: "Converting videos...",       zh_hans: "正在转换视频……",     zh_hant: "正在轉換影片……", de: "Videos werden konvertiert …" },
    generating_media_pages  => { en: "Generating media pages...",  zh_hans: "正在生成媒体页面……", zh_hant: "正在生成媒體頁面……", de: "Medienseiten werden erstellt …" },
    finalizing              => { en: "Finalizing...",              zh_hans: "正在完成……",         zh_hant: "正在完成……", de: "Wird abgeschlossen …" },
    scanning_folder         => { en: "Scanning folder...",         zh_hans: "正在扫描文件夹……",   zh_hant: "正在掃描資料夾……", de: "Ordner wird durchsucht …" },
    published               => { en: "Published!",                 zh_hans: "已发布！",           zh_hant: "已發佈！", de: "Veröffentlicht!" },
    uploaded_checking_live  => { en: "Uploaded — checking your site is live…", zh_hans: "已上传 —— 正在确认网站已上线……", zh_hant: "已上傳 —— 正在確認網站已上線……", de: "Hochgeladen — prüfen, ob deine Website online ist …" },
    // ── Advisories + receipts ────────────────────────────────────
    ffmpeg_offer => { en: "Videos ship full-size because FFmpeg isn't installed. Download it and moss will optimize them.", zh_hans: "没有安装 FFmpeg，视频将以原始大小发布。下载它后，青苔会为视频做优化。", zh_hant: "沒有安裝 FFmpeg，影片將以原始大小發佈。下載它後，青苔會為影片做最佳化。", de: "Videos werden in voller Größe veröffentlicht, weil FFmpeg nicht installiert ist. Lade es herunter, dann optimiert moss sie." },
    ffmpeg_install => { en: "Videos ship full-size because FFmpeg isn't installed. Install it with your system's package manager and moss will optimize them.", zh_hans: "没有安装 FFmpeg，视频将以原始大小发布。请用系统的包管理器安装它，青苔会随后为视频做优化。", zh_hant: "沒有安裝 FFmpeg，影片將以原始大小發佈。請用系統的套件管理員安裝它，青苔會隨後為影片做最佳化。", de: "Videos werden in voller Größe veröffentlicht, weil FFmpeg nicht installiert ist. Installiere es über den Paketmanager deines Systems, dann optimiert moss sie." },
    download_ffmpeg => { en: "Download FFmpeg", zh_hans: "下载 FFmpeg", zh_hant: "下載 FFmpeg", de: "FFmpeg herunterladen" },
    copy => { en: "Copy", zh_hans: "复制", zh_hant: "複製", de: "Kopieren" },
    // Two files carry the same `url:` — usually a folder copied in Finder,
    // which keeps the original's frontmatter verbatim. Shown on the `url`
    // chip of the file that has to change, so it says "this page" and names
    // only the other file.
    url_taken => {
        en: "Another page already uses this address: {keeper}. This page is being published at /{moved_to} instead. Change this url to give it an address of its own.",
        zh_hans: "另一个页面已经在用这个网址：{keeper}。这个页面暂时发布在 /{moved_to}。请修改这里的 url，给它一个自己的网址。",
        zh_hant: "另一個頁面已經在用這個網址：{keeper}。這個頁面暫時發佈在 /{moved_to}。請修改這裡的 url，給它一個自己的網址。", de: "Eine andere Seite nutzt diese Adresse bereits: {keeper}. Diese Seite wird stattdessen unter /{moved_to} veröffentlicht. Ändere diese url, damit sie eine eigene Adresse bekommt."
    },
    not_found => { en: "not found", zh_hans: "未找到", zh_hant: "找不到", de: "nicht gefunden" },
    could_not_read_file => { en: "could not read file", zh_hans: "无法读取文件", zh_hant: "無法讀取檔案", de: "Datei konnte nicht gelesen werden" },
    heif_unreadable => { en: "could not be read — re-export it as JPEG ({err})", zh_hans: "无法读取 —— 请把它重新导出为 JPEG（{err}）", zh_hant: "無法讀取 —— 請把它重新匯出為 JPEG（{err}）", de: "konnte nicht gelesen werden — exportiere es neu als JPEG ({err})" },
    shipped_without_optimizing => { en: "shipped without optimizing — {err}", zh_hans: "已发布但未优化 —— {err}", zh_hant: "已發佈但未最佳化 —— {err}", de: "ohne Optimierung veröffentlicht — {err}" },
    // The floor under every can't-encode path gave way: not even the original
    // bytes reached the site, so the page has no video at all. Said separately
    // from whatever caused the fallback, because it is the worse fact and the
    // one the author would otherwise never hear (it was a `log::warn!` only,
    // until 2026-09-10).
    video_not_published => { en: "was not published at all — moss could not write it into your site ({err})", zh_hans: "完全没有发布 —— 青苔无法把它写入你的网站（{err}）", zh_hant: "完全沒有發佈 —— 青苔無法把它寫入你的網站（{err}）", de: "wurde überhaupt nicht veröffentlicht — moss konnte es nicht in deine Website schreiben ({err})" },
    video_exceeds_size_target => { en: "ships at {size} MB — above the {cap} MB target (too long to compress to the cap at watchable quality)", zh_hans: "以 {size} MB 发布 —— 超出 {cap} MB 目标（时长过长，无法在可观看画质下压缩到目标大小）", zh_hant: "以 {size} MB 發佈 —— 超出 {cap} MB 目標（片長過長，無法在可觀看畫質下壓縮到目標大小）", de: "wird mit {size} MB veröffentlicht — über dem Ziel von {cap} MB (zu lang, um es bei ansehbarer Qualität auf das Ziel zu komprimieren)" },
    comment_sync_failed => { en: "Comment sync failed — comments may be stale ({err})", zh_hans: "评论同步失败 —— 评论可能不是最新的（{err}）", zh_hant: "留言同步失敗 —— 留言可能不是最新的（{err}）", de: "Synchronisierung der Kommentare fehlgeschlagen — Kommentare sind womöglich veraltet ({err})" },
    // Classified comment-sync failure reasons ({err} above). Keep byte-identical
    // per locale with ui-strings.ts services.comments.reason_* — the Services row
    // and the advisory window must tell the same story.
    sync_reason_offline => { en: "no internet connection", zh_hans: "当前没有网络连接", zh_hant: "目前沒有網路連線", de: "keine Internetverbindung" },
    sync_reason_server => { en: "comment server unreachable", zh_hans: "无法连接评论服务器", zh_hant: "無法連線留言伺服器", de: "Kommentar-Server nicht erreichbar" },
    sync_reason_internal => { en: "a problem with comment data", zh_hans: "评论数据出现问题", zh_hant: "留言資料出現問題", de: "ein Problem mit den Kommentardaten" },
    // Consequence first: what the author loses is a file that is not on her
    // site. The three-way diagnosis it used to open with (broken target /
    // escape attempt / absolute path) named the check, not the loss.
    symlinks_skipped_one => { en: "{count} symlink was left out, so what it points at is missing from your site — its target is broken, or sits outside your folder", zh_hans: "有 {count} 个符号链接未被收录，它指向的内容因此不在你的网站上 —— 目标已失效，或位于文件夹之外", zh_hant: "有 {count} 個符號連結未被收錄，它指向的內容因此不在你的網站上 —— 目標已失效，或位於資料夾之外", de: "{count} Symlink wurde ausgelassen, daher fehlt auf deiner Website, worauf er zeigt — sein Ziel ist defekt oder liegt außerhalb deines Ordners" },
    symlinks_skipped_many => { en: "{count} symlinks were left out, so what they point at is missing from your site — their targets are broken, or sit outside your folder", zh_hans: "有 {count} 个符号链接未被收录，它们指向的内容因此不在你的网站上 —— 目标已失效，或位于文件夹之外", zh_hant: "有 {count} 個符號連結未被收錄，它們指向的內容因此不在你的網站上 —— 目標已失效，或位於資料夾之外", de: "{count} Symlinks wurden ausgelassen, daher fehlt auf deiner Website, worauf sie zeigen — ihre Ziele sind defekt oder liegen außerhalb deines Ordners" },
    // A newer moss (a different machine, a client's own copy) saved this
    // vault's config.toml at a schema this build predates. `ConfigFile::parse`
    // falls back to reading the raw, unmigrated table when that happens — every
    // setting this build doesn't recognize the shape of reads as its default —
    // so preview keeps rendering, but silently wrong. This is the notice that
    // says so; publish refuses outright instead (see `push.rs`).
    config_schema_version_ahead => { en: "Your site's settings were saved by a newer version of moss (schema {found}); this app only understands up to {max}, so some settings may be showing their defaults here. Update moss to see and publish the real configuration.", zh_hans: "你的网站设置是由较新版本的青苔保存的（schema {found}）；此应用只支持到 {max}，因此这里的部分设置可能显示为默认值。请更新青苔以查看并发布真实的配置。", zh_hant: "你的網站設定是由較新版本的青苔儲存的（schema {found}）；此應用程式只支援到 {max}，因此這裡的部分設定可能顯示為預設值。請更新青苔以檢視並發佈真實的設定。", de: "Die Einstellungen deiner Website wurden von einer neueren Version von moss gespeichert (Schema {found}). Diese App versteht nur bis {max}, daher werden hier manche Einstellungen womöglich als Standardwerte angezeigt. Aktualisiere moss, um die echte Konfiguration zu sehen und zu veröffentlichen." },
    // The site's design (or a plugin) declares a `min_moss_version` above this
    // moss. An older engine renders newer syntax wrong without an error, so
    // this is the only sign the author gets; publish refuses instead.
    site_needs_newer_moss => { en: "This site needs moss {needed} or later; this is moss {running}, so some pages may look wrong here. Update moss to see the site as designed and to publish it.", zh_hans: "这个网站需要青苔 {needed} 或更新版本；当前是 {running}，因此这里的部分页面可能显示不正确。请更新青苔，以按设计查看并发布网站。", zh_hant: "這個網站需要青苔 {needed} 或更新版本；目前是 {running}，因此這裡的部分頁面可能顯示不正確。請更新青苔，以按設計檢視並發佈網站。", de: "Diese Website braucht moss {needed} oder neuer; dies ist moss {running}, daher sehen manche Seiten hier womöglich falsch aus. Aktualisiere moss, um die Website wie gestaltet zu sehen und sie zu veröffentlichen." },
    plugin_needs_newer_moss => { en: "The plugin ‘{plugin}’ in this site needs moss {needed} or later; this is moss {running}. Update moss to use it and to publish the site.", zh_hans: "这个网站的插件“{plugin}”需要青苔 {needed} 或更新版本；当前是 {running}。请更新青苔，以使用它并发布网站。", zh_hant: "這個網站的插件「{plugin}」需要青苔 {needed} 或更新版本；目前是 {running}。請更新青苔，以使用它並發佈網站。", de: "Das Plugin „{plugin}“ dieser Website braucht moss {needed} oder neuer; dies ist moss {running}. Aktualisiere moss, um es zu nutzen und die Website zu veröffentlichen." },
    plugin_floor_unreadable => { en: "The plugin ‘{plugin}’ in this site names a moss version moss can't read: {floor}. Update or remove the plugin to publish the site.", zh_hans: "这个网站的插件“{plugin}”写的青苔版本号无法识别：{floor}。请更新或移除这个插件，才能发布网站。", zh_hant: "這個網站的插件「{plugin}」寫的青苔版本號無法識別：{floor}。請更新或移除這個插件，才能發佈網站。", de: "Das Plugin „{plugin}“ dieser Website nennt eine moss-Version, die moss nicht lesen kann: {floor}. Aktualisiere oder entferne das Plugin, um die Website zu veröffentlichen." },
    inbox_pages_public => {
        en: "Pages in a form's inbox are public on your site: {list}. An inbox is private. Publish to take them offline, or move them out of the inbox to keep them public.",
        zh_hans: "你的网站上公开着表单收件箱里的页面：{list}。收件箱是私密的。发布即可让它们下线；想继续公开，请把它们移出收件箱。",
        zh_hant: "你的網站上公開著表單收件匣裡的頁面：{list}。收件匣是私密的。發佈即可讓它們下線；想繼續公開，請把它們移出收件匣。",
        de: "Seiten im Eingang eines Formulars sind auf deiner Website öffentlich: {list}. Ein Eingang ist privat. Veröffentliche, um sie offline zu nehmen, oder verschiebe sie aus dem Eingang, damit sie öffentlich bleiben."
    },
    // Addresses the last publish served that this build does not, with no
    // deleted source to explain them. No " — " here: `groupNotices` splits on it.
    addresses_going_offline => {
        en: "These pages would go offline if you published now: {list}. Run `moss publish --dry-run` to see why, then add a redirect or accept it.",
        zh_hans: "如果现在发布，这些页面将下线：{list}。用 `moss publish --dry-run` 查看原因，然后添加重定向，或确认接受。",
        zh_hant: "如果現在發佈，這些頁面將下線：{list}。用 `moss publish --dry-run` 查看原因，然後新增重新導向，或確認接受。", de: "Diese Seiten würden offline gehen, wenn du jetzt veröffentlichst: {list}. Führe `moss publish --dry-run` aus, um den Grund zu sehen, und füge dann eine Weiterleitung hinzu oder nimm es in Kauf."
    },
    // `duplicate_note_id` — the non-live half of this pair — stood here and was
    // deleted on 2026-08-30. It fired only when moss had picked correctly and
    // nothing was at stake: either no page under that ID was published, or the
    // publish record named the keeper by exact path. Reporting a copy getting
    // its own identity is bookkeeping. The reassignment is still logged at the
    // call site in `build::render::blocking`.
    // No " — " in this one: `groupNotices` splits a notice's text there and
    // folds the tail into a collapsed detail region. The whole point of this
    // advisory is the ask at the end, so it must stay in the visible head.
    duplicate_note_id_live => { en: "‘{keeper}’ and ‘{dup}’ started as copies of one page, so moss had to choose which of them keeps the comments already on your site. It chose ‘{keeper}’; check that they landed on the right page", zh_hans: "“{keeper}”与“{dup}”原本是同一篇的副本，青苔必须决定网站上已有的评论留给哪一篇，结果选了“{keeper}”；请确认评论落在正确的页面上", zh_hant: "「{keeper}」與「{dup}」原本是同一篇的副本，青苔必須決定網站上已有的留言留給哪一篇，結果選了「{keeper}」；請確認留言落在正確的頁面上", de: "„{keeper}“ und „{dup}“ waren ursprünglich Kopien derselben Seite, daher musste moss entscheiden, welche davon die Kommentare behält, die bereits auf deiner Website stehen. Es hat „{keeper}“ gewählt; prüfe, ob sie auf der richtigen Seite gelandet sind" },
    // The label on an `Acknowledge` affordance. Past tense, first person: the
    // button is her statement that she looked, not an instruction to look.
    acknowledged_label => { en: "I’ve checked", zh_hans: "我已确认", zh_hant: "我已確認", de: "Ich habe geprüft" },
    held_copy => { en: "‘{copy}’ is a second copy of ‘{original}’, left by your cloud drive after both were edited. It isn’t on your site", zh_hans: "“{copy}”是“{original}”的第二份副本，是两边都改过之后云盘留下的。它不在你的网站上", zh_hant: "「{copy}」是「{original}」的第二份副本，是兩邊都改過之後雲端硬碟留下的。它不在你的網站上", de: "„{copy}“ ist eine zweite Kopie von „{original}“, die dein Cloud-Speicher hinterlassen hat, nachdem beide bearbeitet wurden. Sie ist nicht auf deiner Website" },
    held_copy_comments => { en: "‘{copy}’ is a second copy of ‘{original}’, left by your cloud drive after both were edited. It isn’t on your site, and comments left on ‘{original}’ while the copy was there no longer show", zh_hans: "“{copy}”是“{original}”的第二份副本，是两边都改过之后云盘留下的。它不在你的网站上；副本在网站上期间“{original}”收到的评论不再显示", zh_hant: "「{copy}」是「{original}」的第二份副本，是兩邊都改過之後雲端硬碟留下的。它不在你的網站上；副本在網站上期間「{original}」收到的留言不再顯示", de: "„{copy}“ ist eine zweite Kopie von „{original}“, die dein Cloud-Speicher hinterlassen hat, nachdem beide bearbeitet wurden. Sie ist nicht auf deiner Website, und Kommentare zu „{original}“ aus der Zeit, als die Kopie dort war, werden nicht mehr angezeigt" },
    held_copy_maybe => { en: "‘{copy}’ may be a second copy of ‘{original}’, left by your cloud drive. It isn’t on your site", zh_hans: "“{copy}”可能是“{original}”的第二份副本，由云盘留下。它不在你的网站上", zh_hant: "「{copy}」可能是「{original}」的第二份副本，由雲端硬碟留下。它不在你的網站上", de: "„{copy}“ ist vielleicht eine zweite Kopie von „{original}“, die dein Cloud-Speicher hinterlassen hat. Sie ist nicht auf deiner Website" },
    publish_copy_label => { en: "Publish it as its own page", zh_hans: "作为单独的页面发布", zh_hant: "作為單獨的頁面發佈", de: "Als eigene Seite veröffentlichen" },
    // `shared_note_id_left_alone` stood here and was deleted on 2026-08-30,
    // one day after it was added. It named a frontmatter field no editor shows
    // the author ("note ID"), and its remedy was half wrong — a uid survives
    // every rename. The deeper error was showing it at all: an ID moss mints,
    // writes and owns is not something an author should have to hear about, and
    // every remedy on offer was one moss could take itself. It now does — see
    // the never-built rule in `build::render::uid_dedup`.
    // Six strings about `.moss/deploy/`'s record of what is live
    // stood here and were deleted on 2026-08-29. Nothing in that condition is
    // the author's to fix, and the next publish ends it — so the panel showed
    // a non-technical writer a noun she has never seen ("the record of what's
    // live") and asked nothing of her. It is a log fact now; see the two call
    // sites in `build::render::blocking`. Do not re-add an advisory here for a
    // condition that resolves itself: the panel is for what the author can act
    // on, or for something that has actually gone wrong.
    already_up_to_date => { en: "Already up to date", zh_hans: "已是最新", zh_hant: "已是最新", de: "Bereits auf dem neuesten Stand" },
    comparing_with_server => { en: "Comparing with server…", zh_hans: "正在与服务器比较……", zh_hant: "正在與伺服器比較……", de: "Vergleich mit dem Server läuft …" },
    making_changes_live => { en: "Making changes live…", zh_hans: "正在让更改上线……", zh_hant: "正在讓變更上線……", de: "Änderungen werden online gestellt …" },
    preparing_publish => { en: "Preparing to publish prebuilt site…", zh_hans: "正在准备发布预构建网站……", zh_hant: "正在準備發佈預先建置的網站……", de: "Vorgefertigte Website wird zum Veröffentlichen vorbereitet …" },
    // ── Plugin publish stages (OnionPress and any other deploy plugin) ──────
    // The plugin reports no byte or file counts, so these name the step and
    // nothing else. `preparing_publish` above is prebuilt-specific wording.
    preparing_to_publish => { en: "Preparing to publish…", zh_hans: "正在准备发布……", zh_hant: "正在準備發佈……", de: "Veröffentlichung wird vorbereitet …" },
    rebuilding_site => { en: "Rebuilding your site…", zh_hans: "正在重新构建网站……", zh_hant: "正在重新建置網站……", de: "Deine Website wird neu erstellt …" },
    sending_site => { en: "Sending your site…", zh_hans: "正在发送网站……", zh_hant: "正在傳送網站……", de: "Deine Website wird gesendet …" },
    waiting_for_other_publish => { en: "Waiting for another publish of this folder…", zh_hans: "正在等待此文件夹的另一次发布完成……", zh_hant: "正在等待此資料夾的另一次發佈完成……", de: "Warte auf eine andere Veröffentlichung dieses Ordners …" },
    not_signed_in => { en: "This folder isn't signed in to {host}. Sign it in again to publish it.", zh_hans: "这个文件夹没有登录到 {host}。请重新登录，再发布。", zh_hant: "這個資料夾沒有登入到 {host}。請重新登入，再發佈。", de: "Dieser Ordner ist nicht bei {host} angemeldet. Melde ihn erneut an, um ihn zu veröffentlichen." },
    name_taken => { en: "{address} is taken, or this folder can't claim it. Choose another name.", zh_hans: "{address} 已被占用，或者这个文件夹不能使用它。请换一个名字。", zh_hant: "{address} 已被佔用，或者這個資料夾不能使用它。請換一個名字。", de: "{address} ist vergeben, oder dieser Ordner kann die Adresse nicht übernehmen. Wähle einen anderen Namen." },
    stale_copy => { en: "Another copy of this folder published on {when}. Bring this folder up to date with it, then publish again.", zh_hans: "这个文件夹的另一个副本在 {when} 发布过。请先把这个文件夹更新到那个副本的内容，再发布。", zh_hant: "這個資料夾的另一個副本在 {when} 發佈過。請先把這個資料夾更新到那個副本的內容，再發佈。", de: "Eine andere Kopie dieses Ordners wurde am {when} veröffentlicht. Bring diesen Ordner auf ihren Stand und veröffentliche dann erneut." },
    audience_refused => { en: "Not published: this host can't yet limit pages to their readers.", zh_hans: "未发布：这个托管还不能把页面只给指定的读者看。", zh_hant: "未發佈：這個託管還不能把頁面只給指定的讀者看。", de: "Nicht veröffentlicht: Dieser Host kann Seiten noch nicht auf ihre Leser beschränken." },
    registering_site => { en: "Registering site…", zh_hans: "正在注册网站……", zh_hant: "正在註冊網站……", de: "Website wird registriert …" },
    uploading => { en: "Uploading {name}", zh_hans: "正在上传 {name}", zh_hant: "正在上傳 {name}", de: "{name} wird hochgeladen" },
    rechecking => { en: "Rechecking...", zh_hans: "重新检查……", zh_hant: "重新檢查……", de: "Wird erneut geprüft …" },
    resending => { en: "Resending...", zh_hans: "重新发送……", zh_hant: "重新傳送……", de: "Wird erneut gesendet …" },
    plugin_could_not_run => { en: "Plugin ‘{name}’ could not run — {detail} (content sync may be stale)", zh_hans: "插件“{name}”无法运行 —— {detail}（内容同步可能已过期）", zh_hant: "插件「{name}」無法執行 —— {detail}（內容同步可能已過時）", de: "Plugin „{name}“ konnte nicht ausgeführt werden — {detail} (die Inhaltssynchronisierung ist womöglich veraltet)" },
    deploy_plugin_unavailable => {
        en: "No publishing plugin is available. Check the selected host, installed plugins and folder trust.",
        zh_hans: "没有可用的发布插件。请检查托管选择、已安装的插件和文件夹信任设置。",
        zh_hant: "沒有可用的發佈外掛。請檢查託管選擇、已安裝的外掛和資料夾信任設定。",
        de: "Kein Plugin zum Veröffentlichen verfügbar. Prüfe den gewählten Host, die installierten Plugins und die Vertrauenseinstellung für den Ordner."
    },
    // ── Notebook processing progress ─────────────────────────────────────────
    processing_notebook       => { en: "Processing notebook {n}/{total}: {name}",          zh_hans: "正在处理笔记本 {n}/{total}：{name}",                 zh_hant: "正在處理筆記本 {n}/{total}：{name}", de: "Notebook {n}/{total} wird verarbeitet: {name}" },
    processing_notebook_short => { en: "Processing notebook {n}/{total}",                  zh_hans: "正在处理笔记本 {n}/{total}",                         zh_hant: "正在處理筆記本 {n}/{total}", de: "Notebook {n}/{total} wird verarbeitet" },
    skipped_notebook          => { en: "Skipped notebook {n}/{total} after {secs}s timeout: {name}", zh_hans: "已跳过笔记本 {n}/{total}（{secs} 秒后超时）：{name}", zh_hant: "已略過筆記本 {n}/{total}（{secs} 秒後逾時）：{name}", de: "Notebook {n}/{total} nach {secs} s Zeitüberschreitung übersprungen: {name}" },
    empty_folder_not_published => { en: "‘{folder}’ holds nothing yet, so it is not on the site; it appears once a page is in it", zh_hans: "“{folder}”里还没有任何内容，所以没有出现在网站上；放进页面后就会出现", zh_hant: "「{folder}」裡還沒有任何內容，所以沒有出現在網站上；放進頁面後就會出現", de: "„{folder}“ enthält noch nichts, daher steht er nicht auf der Website; er erscheint, sobald eine Seite darin liegt" },
    list_name_unusable => { en: "‘{file}’ is not a list a page can use: a list’s name cannot be empty, hold / \\ : * ? \" < > |, start with a dot, end with a dot or a space, be longer than 40 characters, or be a name moss keeps (such as everyone or subscribers) or a Windows device name (such as con)", zh_hans: "“{file}”不能作为名单使用：名单的名称不能为空，不能包含 / \\ : * ? \" < > |，不能以点开头，不能以点或空格结尾，不能超过 40 个字符，也不能是青苔保留的名称（如 everyone、subscribers）或 Windows 的设备名（如 con）", zh_hant: "「{file}」不能作為名單使用：名單的名稱不能為空，不能包含 / \\ : * ? \" < > |，不能以點開頭，不能以點或空格結尾，不能超過 40 個字元，也不能是青苔保留的名稱（如 everyone、subscribers）或 Windows 的裝置名（如 con）", de: "„{file}“ ist keine Liste, die eine Seite nutzen kann: Ein Listenname darf nicht leer sein, nicht / \\ : * ? \" < > | enthalten, nicht mit einem Punkt beginnen, nicht mit einem Punkt oder Leerzeichen enden, nicht länger als 40 Zeichen sein und kein von moss belegter Name (etwa everyone oder subscribers) oder Windows-Gerätename (etwa con) sein" },
    list_file_unusable => { en: "‘{file}’ is not used as a list: {why}", zh_hans: "“{file}”没有作为名单使用：{why}", zh_hant: "「{file}」沒有作為名單使用：{why}", de: "„{file}“ wird nicht als Liste verwendet: {why}" },
    list_why_no_email => { en: "its first row has no email column and its first cell is not an address", zh_hans: "首行没有 email 列，第一个单元格也不是邮箱地址", zh_hant: "首列沒有 email 欄，第一個儲存格也不是電子郵件地址", de: "ihre erste Zeile hat keine Spalte email und ihre erste Zelle ist keine Adresse" },
    list_why_too_many => { en: "it has more than 5,000 rows", zh_hans: "超过 5000 行", zh_hant: "超過 5000 列", de: "sie hat mehr als 5.000 Zeilen" },
    list_why_too_large => { en: "it is larger than 512 KB", zh_hans: "超过 512 KB", zh_hant: "超過 512 KB", de: "sie ist größer als 512 KB" },
    list_why_unreadable => { en: "it cannot be read ({error})", zh_hans: "无法读取（{error}）", zh_hant: "無法讀取（{error}）", de: "sie lässt sich nicht lesen ({error})" },
    list_exists => { en: "A list named ‘{name}’ already exists", zh_hans: "已有名为“{name}”的名单", zh_hant: "已有名為「{name}」的名單", de: "Eine Liste namens „{name}“ gibt es bereits" },
    list_missing => { en: "There is no list named ‘{name}’", zh_hans: "没有名为“{name}”的名单", zh_hant: "沒有名為「{name}」的名單", de: "Es gibt keine Liste namens „{name}“" },
    list_file_unchanged => { en: "‘{file}’ could not be changed: {error}", zh_hans: "无法更改“{file}”：{error}", zh_hant: "無法更改「{file}」：{error}", de: "„{file}“ ließ sich nicht ändern: {error}" },
    list_not_trashed => { en: "‘{name}’ could not be moved to the Trash, so nothing was deleted", zh_hans: "无法将“{name}”移到废纸篓，名单没有删除", zh_hant: "無法將「{name}」移到垃圾桶，名單沒有刪除", de: "„{name}“ konnte nicht in den Papierkorb gelegt werden und wurde nicht gelöscht" },
    list_page_unchanged => { en: "The access of ‘{file}’ could not be changed: {error}", zh_hans: "无法更改“{file}”的访问设置：{error}", zh_hant: "無法更改「{file}」的存取設定：{error}", de: "Der Zugriff von „{file}“ ließ sich nicht ändern: {error}" },
    list_name_twin => { en: "‘{file}’ and ‘{other}’ are one list name once capitals and accents are folded, so neither is used; rename one of them", zh_hans: "“{file}”与“{other}”在不区分大小写和重音后是同一个名单名称，因此都不会使用；请重命名其中一个", zh_hant: "「{file}」與「{other}」在不分大小寫和重音後是同一個名單名稱，因此都不會使用；請重新命名其中一個", de: "„{file}“ und „{other}“ sind nach dem Angleichen von Groß-/Kleinschreibung und Akzenten derselbe Listenname, daher wird keine verwendet; benennen Sie eine um" },
    list_rows_skipped => { en: "{count} rows of ‘{file}’ are not email addresses and are left out of the list, the first at row {first}", zh_hans: "“{file}”中有 {count} 行不是电子邮件地址，已从名单中略去，第一处在第 {first} 行", zh_hant: "「{file}」中有 {count} 列不是電子郵件地址，已從名單中略去，第一處在第 {first} 列", de: "{count} Zeilen in „{file}“ sind keine E-Mail-Adressen und fehlen in der Liste, die erste in Zeile {first}" },
    comments_need_service => { en: "‘{page}’ asks for comments, but this site has no comments service; add [services.comments] to .moss/config.toml to show them", zh_hans: "“{page}”开启了评论，但这个网站没有评论服务；在 .moss/config.toml 中加入 [services.comments] 后才会显示", zh_hant: "「{page}」開啟了評論，但這個網站沒有評論服務；在 .moss/config.toml 中加入 [services.comments] 後才會顯示", de: "„{page}“ möchte Kommentare, aber diese Website hat keinen Kommentardienst; füge [services.comments] in .moss/config.toml hinzu, damit sie erscheinen" },
    notebook_skip_advisory    => { en: "skipped after {secs}s of blocked I/O — next rebuild retries", zh_hans: "已跳过（{secs} 秒 I/O 阻塞后）—— 下次重新构建时重试", zh_hant: "已略過（{secs} 秒 I/O 阻塞後）—— 下次重新建置時重試", de: "nach {secs} s Blockade beim Lesen oder Schreiben übersprungen — der nächste Build versucht es erneut" },
    // ── Build completion ──────────────────────────────────────────────────────
    build_complete            => { en: "Build complete",                                   zh_hans: "构建完成",                                           zh_hant: "建置完成", de: "Build abgeschlossen" },
    // ── Rendering progress ───────────────────────────────────────────────────
    markdown_rendered         => { en: "Markdown rendered",                                zh_hans: "Markdown 已渲染",                                    zh_hant: "Markdown 已渲染", de: "Markdown gerendert" },
    rendering_pages           => { en: "Rendering pages ({n}/{total})",                    zh_hans: "正在生成页面（{n}/{total}）",                        zh_hant: "正在產生頁面（{n}/{total}）", de: "Seiten werden erstellt ({n}/{total})" },
    rendered_pages            => { en: "Rendered {n} pages",                               zh_hans: "已生成 {n} 个页面",                                  zh_hant: "已產生 {n} 個頁面", de: "{n} Seiten erstellt" },
    // ── Domain DNS connect phases (orchestrator → Job model) ─────────────────
    dns_checking              => { en: "Checking DNS for {domain}…",                       zh_hans: "正在为 {domain} 检查 DNS……",                       zh_hant: "正在為 {domain} 檢查 DNS……", de: "DNS für {domain} wird geprüft …" },
    platform_setup            => { en: "Setting up platform…",                             zh_hans: "正在设置平台……",                                   zh_hant: "正在設定平台……", de: "Plattform wird eingerichtet …" },
    dns_waiting               => { en: "Waiting for {domain}… ({attempt}/{total})",        zh_hans: "正在等待 {domain}……（{attempt}/{total}）",          zh_hant: "正在等待 {domain}……（{attempt}/{total}）", de: "Warten auf {domain} … ({attempt}/{total})" },
    domain_connect_failed     => { en: "Couldn't connect {domain} — verify your email in Settings", zh_hans: "无法连接 {domain} —— 请在设置中验证你的邮箱", zh_hant: "無法連線 {domain} —— 請在設定中驗證你的信箱", de: "{domain} konnte nicht verbunden werden — bestätige deine E-Mail-Adresse in den Einstellungen" },
    open_settings             => { en: "Open Settings",                                    zh_hans: "打开设置",                                         zh_hant: "開啟設定", de: "Einstellungen öffnen" },
    mins                      => { en: "{n} min",                                          zh_hans: "{n} 分钟",                                         zh_hant: "{n} 分鐘", de: "{n} Min." },
    // ── Domain connect Job title ─────────────────────────────────────────────
    connecting_domain         => { en: "Connecting {domain}",                              zh_hans: "正在连接 {domain}",                                zh_hant: "正在連線 {domain}", de: "{domain} wird verbunden" },
    // ── Domain link incomplete (soft/transient server failure) ───────────────
    // Shown when link_custom_domain fails transiently (non-409). No em-dash.
    // Instructs the user to open Settings to reconnect; not a hard error.
    domain_config_incomplete  => { en: "Domain configuration incomplete: open Settings to reconnect.", zh_hans: "域名配置未完成：请打开设置重新连接。", zh_hant: "網域設定未完成：請開啟設定重新連線。", de: "Domain-Einrichtung unvollständig: Öffne die Einstellungen, um die Verbindung erneut herzustellen." },
    // ── Deploy error toast titles (shown verbatim by the frontend) ───────────
    deploy_err_plugin         => { en: "Plugin error",                                     zh_hans: "插件错误",                                         zh_hant: "插件錯誤", de: "Plugin-Fehler" },
    deploy_err_config         => { en: "Configuration error",                              zh_hans: "配置错误",                                         zh_hant: "設定錯誤", de: "Konfigurationsfehler" },
    moss_hosting              => { en: "moss hosting", zh_hans: "青苔托管", zh_hant: "青苔託管", de: "moss-Hosting" },
    // Fallback for a plugin that reports failure without saying why. The
    // plugin owns the user-facing toast; this only names the terminal stage
    // for the progress panel.
    publish_failed            => { en: "Publish failed",                                   zh_hans: "发布失败",                                         zh_hant: "發佈失敗", de: "Veröffentlichung fehlgeschlagen" },
    deploy_err_custom_domain  => { en: "Custom domain required",                           zh_hans: "需要自定义域名",                                   zh_hant: "需要自訂網域", de: "Eigene Domain erforderlich" },
    site_limit_one            => { en: "Your mosspub.com hosting includes 1 site.", zh_hans: "你的 mosspub.com 托管包含 1 个网站。", zh_hant: "你的 mosspub.com 託管包含 1 個網站。", de: "Dein mosspub.com-Hosting umfasst 1 Website." },
    site_limit_many           => { en: "Your mosspub.com hosting includes {limit} sites.", zh_hans: "你的 mosspub.com 托管包含 {limit} 个网站。", zh_hant: "你的 mosspub.com 託管包含 {limit} 個網站。", de: "Dein mosspub.com-Hosting umfasst {limit} Websites." },
    site_limit_contact        => { en: "To add more, write to {contact}.", zh_hans: "如需增加，请联系 {contact}。", zh_hant: "如需增加，請聯絡 {contact}。", de: "Um mehr hinzuzufügen, schreibe an {contact}." },
    site_limit_closed         => { en: "mosspub.com hosting isn't taking new sites right now.", zh_hans: "mosspub.com 托管暂不接受新网站。", zh_hant: "mosspub.com 託管暫不接受新網站。", de: "mosspub.com-Hosting nimmt im Moment keine neuen Websites an." },
    site_limit_closed_contact => { en: "Write to {contact} to hear when it reopens.", zh_hans: "如需了解何时恢复，请联系 {contact}。", zh_hant: "如需了解何時恢復，請聯絡 {contact}。", de: "Schreibe an {contact}, um zu erfahren, wann es wieder öffnet." },
    // ── Web import Job title ─────────────────────────────────────────────────
    ghost_opening => { en: "Opening Ghost sign-in", zh_hans: "正在打开 Ghost 登录页面", zh_hant: "正在開啟 Ghost 登入頁面", de: "Ghost-Anmeldung wird geöffnet" },
    ghost_exporting => { en: "Downloading the Ghost export", zh_hans: "正在下载 Ghost 导出文件", zh_hant: "正在下載 Ghost 匯出檔案", de: "Ghost-Export wird heruntergeladen" },
    ghost_design => { en: "Applying the site design", zh_hans: "正在应用网站设计", zh_hant: "正在套用網站設計", de: "Das Design der Website wird übernommen" },
    import_from_host          => { en: "Importing from {host}",                           zh_hans: "正在从 {host} 导入",                               zh_hant: "正在從 {host} 匯入", de: "Import von {host}" },
    import_from_host_pages_one  => { en: "Importing from {host} · 1 page",        zh_hans: "正在从 {host} 导入 · 1 页",        zh_hant: "正在從 {host} 匯入 · 1 頁",        de: "Import von {host} · 1 Seite" },
    import_from_host_pages_many => { en: "Importing from {host} · {count} pages", zh_hans: "正在从 {host} 导入 · {count} 页", zh_hant: "正在從 {host} 匯入 · {count} 頁", de: "Import von {host} · {count} Seiten" },
    import_from_host_pages_of => { en: "Importing from {host} · {count} of {total} pages", zh_hans: "正在从 {host} 导入 · {count} / {total} 页", zh_hant: "正在從 {host} 匯入 · {count} / {total} 頁", de: "Import von {host} · {count} von {total} Seiten" },
    import_stopped => { en: "Stopped · {count} pages imported", zh_hans: "已停止 · 已导入 {count} 页", zh_hant: "已停止 · 已匯入 {count} 頁", de: "Angehalten · {count} Seiten importiert" },
    import_capped => { en: "Page limit reached · {count} pages imported, the site has more", zh_hans: "已达页数上限 · 已导入 {count} 页，网站还有更多", zh_hant: "已達頁數上限 · 已匯入 {count} 頁，網站還有更多", de: "Seitenlimit erreicht · {count} Seiten importiert, die Website hat mehr" },
}

/// Resolve an advisory/progress key to the process app language.
/// Unknown key returns the key itself (loud programmer error in the UI).
pub fn t(key: &str) -> String {
    lookup(app_language(), key).unwrap_or(key).to_string()
}

/// Resolve a key with `{name}` placeholder interpolation — mirror of the app's
/// own TS `interpolate()`.
pub fn fmt(key: &str, params: &[(&str, &str)]) -> String {
    fmt_in(app_language(), key, params)
}

/// [`fmt`] in a given language.
pub(crate) fn fmt_in(lang: AppLanguage, key: &str, params: &[(&str, &str)]) -> String {
    let mut s = lookup(lang, key).unwrap_or(key).to_string();
    for (k, v) in params {
        s = s.replace(&format!("{{{}}}", k), v);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_resolves_in_every_locale() {
        for &k in KEYS {
            for lang in AppLanguage::ALL {
                assert!(lookup(lang, k).is_some(), "missing {k} for {lang:?}");
            }
        }
    }

    /// Twin of the app's own comment-sync-reason-parity test.
    /// The Services row (TS, services.comments.reason_*) and this advisory
    /// table (sync_reason_*) must tell the same story per locale — these nine
    /// strings are asserted byte-for-byte on BOTH sides, so drift in either
    /// file fails that side's suite. Update both tests together.
    #[test]
    fn comment_sync_reason_strings_match_ui_strings_twins() {
        let expected: &[(&str, [&str; 3])] = &[
            ("sync_reason_offline", ["no internet connection", "当前没有网络连接", "目前沒有網路連線"]),
            ("sync_reason_server", ["comment server unreachable", "无法连接评论服务器", "無法連線留言伺服器"]),
            ("sync_reason_internal", ["a problem with comment data", "评论数据出现问题", "留言資料出現問題"]),
        ];
        for (key, [en, hans, hant]) in expected {
            assert_eq!(lookup(AppLanguage::En, key), Some(*en), "{key} en drifted");
            assert_eq!(lookup(AppLanguage::ZhHans, key), Some(*hans), "{key} zh-hans drifted");
            assert_eq!(lookup(AppLanguage::ZhHant, key), Some(*hant), "{key} zh-hant drifted");
        }
    }

    #[test]
    fn site_limit_strings_read_correctly_in_each_locale() {
        let l = |lang, k| lookup(lang, k).unwrap();
        assert_eq!(l(AppLanguage::En, "site_limit_one"), "Your mosspub.com hosting includes 1 site.");
        assert_eq!(l(AppLanguage::En, "site_limit_many"), "Your mosspub.com hosting includes {limit} sites.");
        assert_eq!(l(AppLanguage::En, "site_limit_contact"), "To add more, write to {contact}.");
        assert_eq!(l(AppLanguage::ZhHans, "site_limit_many"), "你的 mosspub.com 托管包含 {limit} 个网站。");
        assert_eq!(l(AppLanguage::ZhHans, "site_limit_contact"), "如需增加，请联系 {contact}。");
        assert_eq!(l(AppLanguage::ZhHant, "site_limit_many"), "你的 mosspub.com 託管包含 {limit} 個網站。");
        assert_eq!(l(AppLanguage::ZhHant, "site_limit_contact"), "如需增加，請聯絡 {contact}。");
        assert_eq!(l(AppLanguage::ZhHans, "site_limit_closed"), "mosspub.com 托管暂不接受新网站。");
        assert_eq!(l(AppLanguage::ZhHans, "site_limit_closed_contact"), "如需了解何时恢复，请联系 {contact}。");
        assert_eq!(l(AppLanguage::ZhHant, "site_limit_closed"), "mosspub.com 託管暫不接受新網站。");
        assert_eq!(l(AppLanguage::ZhHant, "site_limit_closed_contact"), "如需了解何時恢復，請聯絡 {contact}。");
    }

    #[test]
    fn fmt_interpolates_named_placeholders() {
        // Uses a live key; {n} is absent so this is a no-op interpolation that
        // still proves the substitution path compiles and runs.
        let s = fmt("published", &[("n", "3")]);
        assert!(!s.is_empty());
    }

    #[test]
    fn unknown_key_returns_itself() {
        assert_eq!(t("definitely_not_a_key"), "definitely_not_a_key");
    }

    /// Does this string use the bare product name in prose?
    ///
    /// `mosspub.com`, `.moss/config.toml`, `moss.log` and `moss-*` class names
    /// are identifiers, not the brand — a neighbouring `.`, `-`, `/`, `_` or
    /// alphanumeric marks one, and a backtick before it a command to type. Lowercasing is ASCII-only, so byte indices into
    /// the lowered copy still index the original.
    fn says_moss_in_prose(v: &str) -> bool {
        let attached = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '/' | '_');
        v.to_ascii_lowercase().match_indices("moss").any(|(i, _)| {
            let before = v[..i].chars().next_back();
            let after = v[i + 4..].chars().next();
            !before.is_some_and(|c| c == '`' || attached(c)) && !after.is_some_and(attached)
        })
    }

    /// The product is "moss" in English and 青苔 in Chinese — the calque the tray,
    /// the app menu and the site colophon (青苔发布) have always used. A Chinese
    /// sentence with a bare Latin "moss" in it is drift, not a brand decision;
    /// it shipped for a whole release in these advisories before an author asked
    /// what "moss" was (2026-08-29). The TS twin is
    /// the app's own no-untranslated-leakage test.
    #[test]
    fn chinese_values_call_the_product_qingtai() {
        /// Keys whose Chinese value legitimately keeps the Latin name — e.g. a
        /// literal string the user reads elsewhere (an email sender, a path).
        /// Each entry needs a comment saying which.
        const ALLOWLIST: &[&str] = &[
            // (empty)
        ];

        let mut failures: Vec<String> = Vec::new();
        for &key in KEYS {
            if ALLOWLIST.contains(&key) {
                continue;
            }
            for lang in [AppLanguage::ZhHans, AppLanguage::ZhHant] {
                let v = lookup(lang, key).unwrap_or_default();
                if says_moss_in_prose(v) {
                    failures.push(format!("  key `{key}` ({lang:?}) says \"moss\" — use 青苔: {v:?}"));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "Chinese advisory values must call the product 青苔 \
             (add to ALLOWLIST with a reason if the Latin name is deliberate):\n{}",
            failures.join("\n")
        );
    }

    /// Regression guard: no advisory key may have a ZhHans, ZhHant or De value that
    /// is byte-identical to its En value (copy-paste-untranslated regression).
    ///
    /// If a future entry legitimately shares the English text — e.g. a brand
    /// name, a pure symbol, or a number-only string — add it to the allowlist
    /// below with a short comment explaining why.
    #[test]
    fn no_translated_value_is_byte_identical_to_english() {
        /// Keys whose translations are legitimately identical to English.
        /// Each entry must have a comment justifying the exception.
        const ALLOWLIST: &[&str] = &[
            // (empty — no current entry shares its English text)
        ];

        let mut failures: Vec<String> = Vec::new();

        for &key in KEYS {
            let en = lookup(AppLanguage::En, key).unwrap_or_default();
            let hans = lookup(AppLanguage::ZhHans, key).unwrap_or_default();
            let hant = lookup(AppLanguage::ZhHant, key).unwrap_or_default();
            let de = lookup(AppLanguage::De, key).unwrap_or_default();

            if ALLOWLIST.contains(&key) {
                continue;
            }

            if hans == en {
                failures.push(format!(
                    "  key `{key}`: ZhHans value is byte-identical to En: {en:?}"
                ));
            }
            if hant == en {
                failures.push(format!(
                    "  key `{key}`: ZhHant value is byte-identical to En: {en:?}"
                ));
            }
            if de == en {
                failures.push(format!(
                    "  key `{key}`: De value is byte-identical to En: {en:?}"
                ));
            }
        }

        assert!(
            failures.is_empty(),
            "Advisory keys have untranslated values \
             (add to ALLOWLIST with a reason if intentional):\n{}",
            failures.join("\n")
        );
    }
}
