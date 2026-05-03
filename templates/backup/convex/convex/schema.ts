import { defineSchema, defineTable } from "convex/server";
import { v } from "convex/values";

export default defineSchema({
  backupManifests: defineTable({
    deviceId: v.string(),
    workspaceId: v.string(),
    backupType: v.string(),
    schemaVersion: v.number(),
    appVersion: v.string(),
    encryptedSizeBytes: v.number(),
    payloadHash: v.string(),
    createdAt: v.number(),
  }).index("by_workspace_created", ["workspaceId", "createdAt"]),
  backupChunks: defineTable({
    manifestId: v.id("backupManifests"),
    deviceId: v.string(),
    workspaceId: v.string(),
    sequence: v.number(),
    encryptedPayloadBase64: v.string(),
    payloadHash: v.string(),
    createdAt: v.number(),
  }).index("by_manifest_sequence", ["manifestId", "sequence"]),
});
