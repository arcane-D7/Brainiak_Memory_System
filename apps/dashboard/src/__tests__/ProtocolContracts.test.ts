import protocolFixture from "../../../../crates/brainiak-contracts/fixtures/protocol-envelope.json";
import { describe, expect, it } from "vitest";

describe("shared protocol contract fixture", () => {
  it("keeps the event envelope versioned and replay-safe", () => {
    expect(protocolFixture.schema_version).toBe(1);
    expect(protocolFixture.protocol).toBe("brainiak-events");
    expect(protocolFixture.protocol_version).toBe("1");
    expect(protocolFixture.idempotency_key).toBeTruthy();
    expect(protocolFixture.capabilities).toContain("replay-safe");
    expect(protocolFixture.payload.status).toBe("ok");
  });
});
