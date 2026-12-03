/**
 * Platform seam for the Forms settings tab: each form's responses from seta,
 * and retrying a delivery that failed.
 */

import { commands } from '../bindings';

export type { FormQuestion, FormResponse, FormSummary, ResponseDelivery } from '../bindings';

export const formsCommands = {
  listForms: commands.emailListForms,
  formResponses: commands.emailFormResponses,
  retryDelivery: commands.emailRetryDelivery,
};
