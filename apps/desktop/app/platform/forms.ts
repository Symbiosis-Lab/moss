/**
 * Platform seam for the Forms settings tab. Two kinds of form share it:
 * subscribe forms, whose responses seta keeps and sends on, and request forms,
 * whose answers the folder already holds. seta failing (no newsletter, no
 * network) costs only the subscribe half, so request forms list offline.
 */

import { commands, type FormSummary } from '../bindings';

export type { FormQuestion, FormResponse, FormSummary, ResponseDelivery } from '../bindings';

export type FormKind = 'subscribe' | 'request';
export type ListedForm = FormSummary & { kind: FormKind };

/** A subscribe scope and a request form may share a name; this tells them apart. */
export const formKey = (form: Pick<ListedForm, 'kind' | 'scope'>): string => `${form.kind}:${form.scope}`;

const tag = (kind: FormKind) => (forms: FormSummary[]): ListedForm[] => forms.map((f) => ({ ...f, kind }));

export const formsCommands = {
  async listForms(projectPath: string) {
    const [local, seta] = await Promise.all([
      commands.requestForms(projectPath),
      commands.emailListForms(projectPath).catch((e: unknown) => ({ status: 'error' as const, error: String(e) })),
    ]);
    const halves = [[seta, 'subscribe'], [local, 'request']] as const;
    const data = halves.flatMap(([r, kind]) => (r.status === 'ok' ? tag(kind)(r.data) : []));
    const failed = halves.map(([r]) => r).find((r) => r.status === 'error');
    // A failure is the tab's answer only when it leaves nothing to list.
    return data.length || !failed ? { status: 'ok' as const, data } : failed;
  },
  formResponses: (projectPath: string, form: Pick<ListedForm, 'kind' | 'scope'>) =>
    form.kind === 'request'
      ? commands.requestFormEntries(projectPath, form.scope)
      : commands.emailFormResponses(projectPath, form.scope),
  retryDelivery: commands.emailRetryDelivery,
};
