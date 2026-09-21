import type { ChatTransport } from "./chatTypes";
import { gatewayChatAdapter } from "./adapters/gatewayChatAdapter";

/** Active transport. The harness adapter replaces this when its protocol
 * lands; UI code only ever imports this accessor (audit §7.3). */
export const chatTransport: ChatTransport = gatewayChatAdapter;
