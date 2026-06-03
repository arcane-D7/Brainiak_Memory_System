import * as vscode from 'vscode';
import { Config } from './config';
import { OpenAIClient } from './openaiClient';

const MAX_PREFIX = 4000;
const MAX_SUFFIX = 1000;

export class ByokInlineProvider implements vscode.InlineCompletionItemProvider {
  private pending?: AbortController;

  constructor(
    private readonly config: Config,
    private readonly client: OpenAIClient,
  ) {}

  async provideInlineCompletionItems(
    document: vscode.TextDocument,
    position: vscode.Position,
    _context: vscode.InlineCompletionContext,
    token: vscode.CancellationToken,
  ): Promise<vscode.InlineCompletionItem[] | undefined> {
    const inline = this.config.inline;
    if (!inline.enabled || !inline.model || !this.config.baseUrl) {
      return undefined;
    }
    if (!(await this.config.hasApiKey())) {
      return undefined;
    }

    // Debounce.
    await delay(inline.debounceMs);
    if (token.isCancellationRequested) {
      return undefined;
    }

    this.pending?.abort();
    const controller = new AbortController();
    this.pending = controller;
    token.onCancellationRequested(() => controller.abort());

    const fullStart = new vscode.Position(0, 0);
    const prefixRange = new vscode.Range(fullStart, position);
    let prefix = document.getText(prefixRange);
    if (prefix.length > MAX_PREFIX) {
      prefix = prefix.slice(prefix.length - MAX_PREFIX);
    }

    const lastLine = document.lineCount - 1;
    const docEnd = document.lineAt(lastLine).range.end;
    let suffix = document.getText(new vscode.Range(position, docEnd));
    if (suffix.length > MAX_SUFFIX) {
      suffix = suffix.slice(0, MAX_SUFFIX);
    }

    try {
      const text = await this.client.complete(
        inline.model,
        prefix,
        suffix,
        inline.maxTokens,
        inline.mode,
        controller.signal,
      );
      if (!text || token.isCancellationRequested) {
        return undefined;
      }
      return [new vscode.InlineCompletionItem(text, new vscode.Range(position, position))];
    } catch (err) {
      if (!controller.signal.aborted) {
        console.error('[BYOK Bridge] inline completion error:', err);
      }
      return undefined;
    }
  }
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
