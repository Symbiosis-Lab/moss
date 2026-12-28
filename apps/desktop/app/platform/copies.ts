/**
 * The platform seam for sending a post's copies to other networks: one call,
 * each copy streamed as it starts and as it ends.
 */
import { commands, type AdoptRefusal, type Cause, type ChannelChoice, type HeldWhy, type Sent, type SendRequest } from "../bindings";
import { Channel } from "./invoke";
import { info, error } from "@symbiosis-lab/moss-ui/ui/log";

export type { AdoptRefusal, Cause, ChannelChoice, HeldWhy, Sent, SendRequest };

export const readPostChannels = (folder: string, source: string) => commands.readPostChannels(folder, source);
export const setPostChannel = (folder: string, source: string, channel: string, on: boolean) => commands.setPostChannel(folder, source, channel, on);
export const postAgain = (folder: string, source: string, channel: string, again: boolean) => commands.postAgain(folder, source, channel, again);
export const skipCopy = (folder: string, source: string, channel: string) => commands.skipCopy(folder, source, channel);
export const confirmCopy = (channel: string) => commands.confirmCopy(channel);
export const stopCopies = () => commands.stopCopies();
export const removeCopy = (folder: string, source: string, channel: string, remove: boolean) => commands.removeCopy(folder, source, channel, remove);
export const checkCopies = (folder: string, source: string) => commands.checkCopies(folder, source);
export const adoptCopyAt = (folder: string, source: string, channel: string, url: string) => commands.adoptCopy(folder, source, channel, url);

/** What a send did: its copies; `unsent` when it could not run, so nothing went; `null` when the call broke, which may have sent. */
export type CopiesAnswer = Sent[] | { unsent: HeldWhy } | null;

export async function sendCopies(
  folderPath: string,
  siteUrl: string,
  checkPages: boolean,
  request: SendRequest,
  onCopy: (sent: Sent) => void,
): Promise<CopiesAnswer> {
  const channel = new Channel<Sent>();
  channel.onmessage = onCopy;
  const result = await commands.sendCopies(folderPath, siteUrl, checkPages, request, channel).catch((e) => ({ status: "error" as const, error: String(e) }));
  if (result.status !== "ok") {
    error(`❌ 🚀 [DEPLOY] Copies not sent: ${result.error}`);
    return null;
  }
  if (result.data.answer === "unsent") {
    info(`🚀 [DEPLOY] Copies not sent: ${result.data.why}`);
    return { unsent: result.data.why };
  }
  for (const s of result.data.copies) info(`🚀 [DEPLOY] ${s.source_path} on ${s.channel}: ${s.outcome}`);
  return result.data.copies;
}

/**
 * Send on `channels` in turn: what a stop left, without the drafts already saved
 * on the post's other channels, which a send of the whole post opens again. A
 * page the author shuts stops it too, and so does a send that could not run or
 * broke; the channels behind are answered as stopped. A post that is not on the
 * site is so for every channel, so that is the whole answer. `goesOn` is asked before each.
 */
export function sendLeft(channels: readonly string[], skipped: ReadonlySet<string>, goesOn: () => boolean): typeof sendCopies {
  return async (folderPath, siteUrl, checkPages, request, onCopy) => {
    const sent: Sent[] = [];
    let stopped = false;
    for (const channel of channels) {
      let opened = false;
      const held = (why: HeldWhy): Sent[] => [{ source_path: request.only_source, channel, outcome: "held", why, reason: "", write_back: null }];
      if (stopped || !goesOn()) {
        stopped = true;
        sent.push(...held("stopped"));
        continue;
      }
      const answer = await sendCopies(folderPath, siteUrl, checkPages, { ...request, only_channel: channel }, (s) => {
        opened ||= s.outcome === "open";
        onCopy(s);
      });
      if (!Array.isArray(answer)) {
        if (answer?.unsent === "not_published") return answer;
        stopped = true;
        sent.push(...(answer ? held(answer.unsent) : [{ source_path: request.only_source, channel, outcome: "unconfirmed" as const, reason: "", author_looks: false, write_back: null }]));
        continue;
      }
      sent.push(...answer);
      const out = answer.some((s) => s.outcome === "posted" || s.outcome === "updated");
      stopped = !skipped.has(channel) && (answer.some((s) => s.outcome === "held" && s.why === "stopped") || (opened && !out));
    }
    return sent;
  };
}

/** Signing in with a session already there asks the network whose it is. False when the sign-in could not run. */
export async function askWhoIsSignedIn(channel: string): Promise<boolean> {
  const res = await commands.connectAccount(channel, {}).catch(() => null);
  return res?.status === "ok";
}
