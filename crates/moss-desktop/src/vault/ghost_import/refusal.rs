//! Why a Ghost import stopped, for the reasons an author can act on. The import
//! door and the progress panel show these words as they are.
use crate::infra::app_config::{app_language, AppLanguage};

pub(crate) enum Refusal {
    TooLarge,
    CommentsTooLarge,
    Unreachable,
    RequestFailed,
    SessionExpired,
    PartFailed,
    NoContentAccess,
    ContentOnly,
    ReadersIncomplete,
    ImportRunning,
    ReadersWaiting,
    AddressChanged,
    SignInAgain,
    SignInTimedOut,
    ListChanged,
    SignInToVerify,
}

impl From<Refusal> for String {
    fn from(refusal: Refusal) -> Self {
        let lang = app_language();
        match refusal {
            Refusal::TooLarge => match lang {
                AppLanguage::En => "The Ghost export is too large to import in this version.",
                AppLanguage::ZhHans => "Ghost 导出的内容太大，此版本无法导入。",
                AppLanguage::ZhHant => "Ghost 匯出的內容太大，此版本無法匯入。",
                AppLanguage::De => "Der Ghost-Export ist zu groß für den Import in dieser Version.",
            },
            Refusal::CommentsTooLarge => match lang {
                AppLanguage::En => "Ghost comments exceed this version's import limit.",
                AppLanguage::ZhHans => "Ghost 评论的数量超出此版本的导入上限。",
                AppLanguage::ZhHant => "Ghost 留言的數量超出此版本的匯入上限。",
                AppLanguage::De => "Die Ghost-Kommentare überschreiten das Importlimit dieser Version.",
            },
            Refusal::Unreachable => match lang {
                AppLanguage::En => "Could not reach the Ghost site.",
                AppLanguage::ZhHans => "无法连接到 Ghost 网站。",
                AppLanguage::ZhHant => "無法連線到 Ghost 網站。",
                AppLanguage::De => "Die Ghost-Website ist nicht erreichbar.",
            },
            Refusal::RequestFailed => match lang {
                AppLanguage::En => "The Ghost request failed.",
                AppLanguage::ZhHans => "对 Ghost 的请求失败。",
                AppLanguage::ZhHant => "對 Ghost 的請求失敗。",
                AppLanguage::De => "Die Anfrage an Ghost ist fehlgeschlagen.",
            },
            Refusal::SessionExpired => match lang {
                AppLanguage::En => "The Ghost session expired. Sign in again.",
                AppLanguage::ZhHans => "Ghost 登录已过期。请重新登录。",
                AppLanguage::ZhHant => "Ghost 登入已過期。請重新登入。",
                AppLanguage::De => "Die Ghost-Sitzung ist abgelaufen. Melde dich erneut an.",
            },
            Refusal::PartFailed => match lang {
                AppLanguage::En => "Ghost could not export this part of the site.",
                AppLanguage::ZhHans => "Ghost 无法导出网站的这一部分。",
                AppLanguage::ZhHant => "Ghost 無法匯出網站的這一部分。",
                AppLanguage::De => "Ghost konnte diesen Teil der Website nicht exportieren.",
            },
            Refusal::NoContentAccess => match lang {
                AppLanguage::En => "This Ghost account cannot export content.",
                AppLanguage::ZhHans => "此 Ghost 账号无法导出内容。",
                AppLanguage::ZhHant => "此 Ghost 帳號無法匯出內容。",
                AppLanguage::De => "Dieses Ghost-Konto kann keine Inhalte exportieren.",
            },
            Refusal::ContentOnly => match lang {
                AppLanguage::En => "This Ghost account could export content only.",
                AppLanguage::ZhHans => "此 Ghost 账号只能导出内容。",
                AppLanguage::ZhHant => "此 Ghost 帳號只能匯出內容。",
                AppLanguage::De => "Dieses Ghost-Konto konnte nur Inhalte exportieren.",
            },
            Refusal::ReadersIncomplete => match lang {
                AppLanguage::En => "Ghost returned an incomplete reader list. Try importing again.",
                AppLanguage::ZhHans => "Ghost 返回的读者名单不完整。请重新导入。",
                AppLanguage::ZhHant => "Ghost 傳回的讀者名單不完整。請重新匯入。",
                AppLanguage::De => "Ghost hat eine unvollständige Leserliste geliefert. Importiere noch einmal.",
            },
            Refusal::ImportRunning => match lang {
                AppLanguage::En => "Finish the current Ghost import first.",
                AppLanguage::ZhHans => "请先完成当前的 Ghost 导入。",
                AppLanguage::ZhHant => "請先完成目前的 Ghost 匯入。",
                AppLanguage::De => "Schließe zuerst den laufenden Ghost-Import ab.",
            },
            Refusal::ReadersWaiting => match lang {
                AppLanguage::En => "Readers from your last import are still waiting. Discard them first.",
                AppLanguage::ZhHans => "上次导入的读者仍在等待。请先放弃他们。",
                AppLanguage::ZhHant => "上次匯入的讀者仍在等待。請先捨棄他們。",
                AppLanguage::De => "Leser aus deinem letzten Import warten noch. Verwirf sie zuerst.",
            },
            Refusal::AddressChanged => match lang {
                AppLanguage::En => "Ghost's sign-in address changed. Continue again to see it.",
                AppLanguage::ZhHans => "Ghost 的登录地址已更改。请再次点击“继续”查看。",
                AppLanguage::ZhHant => "Ghost 的登入地址已更改。請再按一次「繼續」查看。",
                AppLanguage::De => "Die Anmeldeadresse von Ghost hat sich geändert. Klicke erneut auf „Weiter“, um sie zu sehen.",
            },
            Refusal::SignInAgain => match lang {
                AppLanguage::En => "Ghost returned more than one admin session. Sign in again.",
                AppLanguage::ZhHans => "Ghost 返回了多个管理员会话。请重新登录。",
                AppLanguage::ZhHant => "Ghost 傳回了多個管理員工作階段。請重新登入。",
                AppLanguage::De => "Ghost hat mehr als eine Admin-Sitzung geliefert. Melde dich erneut an.",
            },
            Refusal::SignInTimedOut => match lang {
                AppLanguage::En => "Ghost sign-in timed out.",
                AppLanguage::ZhHans => "Ghost 登录超时。",
                AppLanguage::ZhHant => "Ghost 登入逾時。",
                AppLanguage::De => "Die Anmeldung bei Ghost hat zu lange gedauert.",
            },
            Refusal::ListChanged => match lang {
                AppLanguage::En => "The waiting reader list changed. Open its report again.",
                AppLanguage::ZhHans => "等待中的读者名单已更改。请重新打开报告。",
                AppLanguage::ZhHant => "等待中的讀者名單已更改。請重新開啟報告。",
                AppLanguage::De => "Die Liste der wartenden Leser hat sich geändert. Öffne den Bericht erneut.",
            },
            Refusal::SignInToVerify => match lang {
                AppLanguage::En => "Sign in to Ghost to verify newsletter membership.",
                AppLanguage::ZhHans => "请登录 Ghost，以确认谁订阅了电子报。",
                AppLanguage::ZhHant => "請登入 Ghost，以確認誰訂閱了電子報。",
                AppLanguage::De => "Melde dich bei Ghost an, um die Newsletter-Abos zu prüfen.",
            },
        }
        .into()
    }
}
