import * as vscode from 'vscode';

/**
 * Runs shell commands inside VS Code integrated terminals using shell
 * integration so output and exit codes can be captured, then handed back to
 * the agent as a Language Model Tool result. Because tool results are
 * interpreted within the same chat turn, the output is processed by the
 * model currently selected in chat — never the CLI/auto fallback.
 */

const DEFAULT_TIMEOUT_MS = 120_000;
const SHELL_INTEGRATION_TIMEOUT_MS = 5_000;
const MAX_OUTPUT_CHARS = 60_000;

export interface RunCommandInput {
  command: string;
  cwd?: string;
  timeoutMs?: number;
  background?: boolean;
}

export interface GetOutputInput {
  id: string;
}

export interface RunResult {
  id: string;
  output: string;
  exitCode: number | undefined;
  completed: boolean;
  shellIntegration: boolean;
}

interface RunningCommand {
  id: string;
  terminal: vscode.Terminal;
  command: string;
  buffer: string;
  done: boolean;
  exitCode: number | undefined;
  completion: Promise<void>;
}

export class TerminalRunner implements vscode.Disposable {
  private counter = 0;
  private readonly running = new Map<string, RunningCommand>();

  async run(input: RunCommandInput, token: vscode.CancellationToken): Promise<RunResult> {
    const id = `byok-term-${++this.counter}`;
    const terminal = vscode.window.createTerminal({
      name: `BYOK Tool ${this.counter}`,
      cwd: input.cwd,
    });
    terminal.show(false);

    const si = await waitForShellIntegration(terminal);
    if (!si) {
      // No shell integration available: best effort, cannot capture output.
      terminal.sendText(input.command, true);
      return { id, output: '', exitCode: undefined, completed: false, shellIntegration: false };
    }

    const execution = si.executeCommand(input.command);
    const rec: RunningCommand = {
      id,
      terminal,
      command: input.command,
      buffer: '',
      done: false,
      exitCode: undefined,
      completion: Promise.resolve(),
    };
    this.running.set(id, rec);

    const endPromise = new Promise<number | undefined>((resolve) => {
      const d = vscode.window.onDidEndTerminalShellExecution((e) => {
        if (e.execution === execution) {
          d.dispose();
          resolve(e.exitCode);
        }
      });
    });

    const readPromise = (async () => {
      for await (const chunk of execution.read()) {
        rec.buffer += chunk;
        if (rec.buffer.length > MAX_OUTPUT_CHARS * 2) {
          rec.buffer = rec.buffer.slice(rec.buffer.length - MAX_OUTPUT_CHARS * 2);
        }
      }
    })();

    rec.completion = (async () => {
      await readPromise;
      rec.exitCode = await endPromise;
      rec.done = true;
    })();

    if (input.background) {
      return { id, output: clampOutput(stripAnsi(rec.buffer)), exitCode: undefined, completed: false, shellIntegration: true };
    }

    const timeoutMs = input.timeoutMs && input.timeoutMs > 0 ? input.timeoutMs : DEFAULT_TIMEOUT_MS;
    const winner = await Promise.race([
      rec.completion.then(() => 'done' as const),
      delay(timeoutMs).then(() => 'timeout' as const),
      whenCancelled(token).then(() => 'cancelled' as const),
    ]);

    if (winner === 'done') {
      this.running.delete(id);
      return {
        id,
        output: clampOutput(stripAnsi(rec.buffer)),
        exitCode: rec.exitCode,
        completed: true,
        shellIntegration: true,
      };
    }

    // Timed out or cancelled: leave it running so it can be polled.
    return {
      id,
      output: clampOutput(stripAnsi(rec.buffer)),
      exitCode: undefined,
      completed: false,
      shellIntegration: true,
    };
  }

  getOutput(id: string): RunResult | undefined {
    const rec = this.running.get(id);
    if (!rec) {
      return undefined;
    }
    if (rec.done) {
      this.running.delete(id);
    }
    return {
      id,
      output: clampOutput(stripAnsi(rec.buffer)),
      exitCode: rec.exitCode,
      completed: rec.done,
      shellIntegration: true,
    };
  }

  dispose(): void {
    for (const rec of this.running.values()) {
      rec.terminal.dispose();
    }
    this.running.clear();
  }
}

export class ByokRunCommandTool implements vscode.LanguageModelTool<RunCommandInput> {
  constructor(private readonly runner: TerminalRunner) {}

  async prepareInvocation(
    options: vscode.LanguageModelToolInvocationPrepareOptions<RunCommandInput>,
  ): Promise<vscode.PreparedToolInvocation> {
    const cmd = options.input.command ?? '';
    return {
      invocationMessage: `Running: \`${cmd}\``,
      confirmationMessages: {
        title: 'Run terminal command (BYOK Bridge)',
        message: new vscode.MarkdownString(`Run this command in the integrated terminal?\n\n\`\`\`\n${cmd}\n\`\`\``),
      },
    };
  }

  async invoke(
    options: vscode.LanguageModelToolInvocationOptions<RunCommandInput>,
    token: vscode.CancellationToken,
  ): Promise<vscode.LanguageModelToolResult> {
    const input = options.input;
    if (!input?.command || !input.command.trim()) {
      return new vscode.LanguageModelToolResult([
        new vscode.LanguageModelTextPart('Error: no command provided.'),
      ]);
    }

    const result = await this.runner.run(input, token);
    return new vscode.LanguageModelToolResult([
      new vscode.LanguageModelTextPart(formatResult(result, input.command)),
    ]);
  }
}

export class ByokGetOutputTool implements vscode.LanguageModelTool<GetOutputInput> {
  constructor(private readonly runner: TerminalRunner) {}

  async invoke(
    options: vscode.LanguageModelToolInvocationOptions<GetOutputInput>,
    _token: vscode.CancellationToken,
  ): Promise<vscode.LanguageModelToolResult> {
    const id = options.input?.id;
    if (!id) {
      return new vscode.LanguageModelToolResult([
        new vscode.LanguageModelTextPart('Error: no terminal id provided.'),
      ]);
    }
    const result = this.runner.getOutput(id);
    if (!result) {
      return new vscode.LanguageModelToolResult([
        new vscode.LanguageModelTextPart(`No active command found for id "${id}" (it may have finished and been collected).`),
      ]);
    }
    return new vscode.LanguageModelToolResult([
      new vscode.LanguageModelTextPart(formatResult(result, undefined)),
    ]);
  }
}

function formatResult(result: RunResult, command: string | undefined): string {
  const lines: string[] = [];
  if (command) {
    lines.push(`Command: ${command}`);
  }
  lines.push(`Terminal id: ${result.id}`);
  if (!result.shellIntegration) {
    lines.push(
      'Status: started without shell integration — output could not be captured. The command is running in a visible terminal.',
    );
    return lines.join('\n');
  }
  if (result.completed) {
    lines.push(`Status: completed (exit code ${result.exitCode ?? 'unknown'})`);
  } else {
    lines.push(
      `Status: still running. Call byok_get_terminal_output with id "${result.id}" to fetch more output.`,
    );
  }
  lines.push('--- output ---');
  lines.push(result.output.length ? result.output : '(no output captured yet)');
  return lines.join('\n');
}

function waitForShellIntegration(
  terminal: vscode.Terminal,
  timeoutMs = SHELL_INTEGRATION_TIMEOUT_MS,
): Promise<vscode.TerminalShellIntegration | undefined> {
  if (terminal.shellIntegration) {
    return Promise.resolve(terminal.shellIntegration);
  }
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      sub.dispose();
      resolve(terminal.shellIntegration);
    }, timeoutMs);
    const sub = vscode.window.onDidChangeTerminalShellIntegration((e) => {
      if (e.terminal === terminal) {
        clearTimeout(timer);
        sub.dispose();
        resolve(e.shellIntegration);
      }
    });
  });
}

function whenCancelled(token: vscode.CancellationToken): Promise<void> {
  if (token.isCancellationRequested) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    const d = token.onCancellationRequested(() => {
      d.dispose();
      resolve();
    });
  });
}

function clampOutput(s: string): string {
  if (s.length <= MAX_OUTPUT_CHARS) {
    return s;
  }
  return `…(truncated)\n${s.slice(s.length - MAX_OUTPUT_CHARS)}`;
}

function stripAnsi(s: string): string {
  // CSI sequences and OSC sequences. Built from char codes to avoid embedding
  // control characters directly in regex literals.
  const esc = String.fromCharCode(27);
  const bel = String.fromCharCode(7);
  const csi = new RegExp(esc + '[@-_][0-?]*[ -/]*[@-~]', 'g');
  const osc = new RegExp(esc + '\\][\\s\\S]*?(?:' + bel + '|' + esc + '\\\\)', 'g');
  return s.replace(csi, '').replace(osc, '');
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
