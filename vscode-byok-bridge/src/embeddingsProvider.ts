import * as vscode from 'vscode';
import { Config } from './config';
import { OpenAIClient } from './openaiClient';

/**
 * Registers a BYOK embeddings provider via the proposed `embeddings` API.
 * NOTE: Copilot's @workspace semantic index uses GitHub's own embeddings and
 * will NOT call this provider. This is exposed for other extensions / your own
 * tooling that opt into the `byok-embeddings` model id.
 */
export class ByokEmbeddingsProvider {
  constructor(
    private readonly config: Config,
    private readonly client: OpenAIClient,
  ) {}

  async provideEmbeddings(
    input: string[],
    token: vscode.CancellationToken,
  ): Promise<{ values: number[] }[]> {
    const model = this.config.embeddings.model;
    if (!model) {
      return [];
    }
    const controller = new AbortController();
    token.onCancellationRequested(() => controller.abort());
    const vectors = await this.client.embed(model, input, controller.signal);
    return vectors.map((values) => ({ values }));
  }
}
