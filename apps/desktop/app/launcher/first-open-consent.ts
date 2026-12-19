// The beta's one question: may crash reports and the support log stream be
// sent? Rust holds the answer and sends nothing without a yes; this only asks.
import { reportsAnswer, saveReportsAnswer } from "../platform/launcher-window";
import { t, getLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { BaseModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal";
import { runAction } from "@symbiosis-lab/moss-ui/ui/shared/ui/run-action";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";

/** A link to the privacy page in the app's language, where the page has it. */
export function privacyLink(label: string): HTMLAnchorElement {
  const locale = getLocale();
  const url = `https://mosspub.com/${locale.startsWith("zh") ? `${locale}/` : ""}privacy/`;
  const link = document.createElement("a");
  link.href = url;
  link.className = "launcher__privacy-link";
  link.textContent = label;
  link.addEventListener("click", (e) => {
    e.preventDefault();
    void openExternal(url).catch(() => {});
  });
  return link;
}

/**
 * Two equal answers and no default: focus starts on the title and neither
 * button is primary, so Return answers nothing. Escape is Don't Send, and a
 * click outside is not an answer.
 */
class FirstOpenConsent extends BaseModal {
  private title!: HTMLElement;
  private answering = false;

  constructor(private readonly answered: () => void) {
    super();
    this.container.classList.add("moss-modal--confirm", "first-open-consent");
  }

  protected dismissable(): boolean {
    return false;
  }

  protected initialFocus(): HTMLElement {
    return this.title;
  }

  renderContent(): HTMLElement {
    const content = document.createElement("div");
    content.className = "moss-stack";

    this.title = document.createElement("h2");
    this.title.className = "moss-modal-title";
    this.title.tabIndex = -1;
    this.title.textContent = t("first_open.title");

    const body = document.createElement("p");
    body.id = "first-open-consent-body";
    body.className = "moss-modal-body";
    body.append(t("first_open.body"), " ", privacyLink(t("first_open.link")));
    this.container.setAttribute("aria-describedby", body.id);

    const no = this.answerButton(t("first_open.no"), false);
    const actions = document.createElement("div");
    actions.className = "moss-modal-actions";
    actions.append(no, this.answerButton(t("first_open.yes"), true));
    this.escapeHandler = (e) => {
      if (e.key === "Escape") no.click();
    };

    content.append(this.title, body, actions);
    return content;
  }

  private answerButton(label: string, send: boolean): HTMLButtonElement {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "moss-btn moss-btn--small moss-btn-secondary";
    button.textContent = label;
    button.addEventListener("click", () => void this.answer(button, send));
    return button;
  }

  private async answer(trigger: HTMLButtonElement, send: boolean): Promise<void> {
    if (this.answering) return;
    this.answering = true;
    const saved = await runAction({
      name: send ? "first-open.reports-yes" : "first-open.reports-no",
      trigger,
      run: () => saveReportsAnswer(send).then(() => true),
      failMessage: () => t("appsettings.save_failed"),
    });
    this.answering = false;
    // A no holds in Rust even unsaved, so a full disk keeps nobody here.
    if (!saved && send) return;
    this.destroy();
    this.answered();
  }
}

/**
 * Ask if no answer is stored; resolves once nothing is left to ask. Settings
 * that cannot be read send nothing, and an answer could not be saved in them.
 */
export async function askOnFirstOpen(): Promise<void> {
  const unanswered = await reportsAnswer().then((answer) => answer === null, () => false);
  if (!unanswered) return;
  await new Promise<void>((answered) => new FirstOpenConsent(answered).open());
}
