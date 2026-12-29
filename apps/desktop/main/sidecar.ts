import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';

interface JsonRpcResponse {
  jsonrpc: string;
  id: number | string | null;
  result?: unknown;
  error?: {
    code: number;
    message: string;
    data?: unknown;
  };
}

interface PendingCall {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
}

export class DaemonSidecarClient {
  private proc: ChildProcessWithoutNullStreams | null = null;
  private nextId = 1;
  private pending = new Map<number, PendingCall>();

  constructor(
    private readonly binaryPath: string,
    private readonly envProvider?: () => Record<string, string>,
  ) {}

  static resolveBinaryPath(): string {
    if (process.env.DUANWEN_DAEMON_PATH) {
      return process.env.DUANWEN_DAEMON_PATH;
    }
    const exeName = process.platform === 'win32' ? 'duanwen-daemon.exe' : 'duanwen-daemon';
    const resourcesPath = (process as NodeJS.Process & { resourcesPath?: string }).resourcesPath;
    const candidates = [
      resourcesPath ? path.join(resourcesPath, 'bin', exeName) : '',
      path.resolve(__dirname, '../../../../target/debug', exeName),
      path.resolve(__dirname, '../../../../target/release', exeName),
    ];
    for (const candidate of candidates) {
      if (candidate && fs.existsSync(candidate)) {
        return candidate;
      }
    }
    return candidates[1];
  }

  start(): void {
    if (this.proc) {
      return;
    }
    const extraEnv = this.envProvider ? this.envProvider() : {};
    const child = spawn(this.binaryPath, [], {
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
      env: { ...process.env, ...extraEnv },
    });
    this.proc = child;

    const rl = readline.createInterface({ input: child.stdout });
    rl.on('line', (line) => {
      const trimmed = line.trim();
      if (!trimmed) {
        return;
      }
      try {
        const msg = JSON.parse(trimmed) as JsonRpcResponse;
        if (typeof msg.id === 'number') {
          const entry = this.pending.get(msg.id);
          if (!entry) {
            return;
          }
          this.pending.delete(msg.id);
          if (msg.error) {
            const err = new Error(msg.error.message);
            (err as Error & { code?: number; data?: unknown }).code = msg.error.code;
            (err as Error & { code?: number; data?: unknown }).data = msg.error.data;
            entry.reject(err);
          } else {
            entry.resolve(msg.result);
          }
        }
      } catch {
        // Ignore non-JSON diagnostic lines if any
      }
    });

    child.on('exit', () => {
      for (const [, call] of this.pending) {
        call.reject(new Error('后端排版引擎已意外退出'));
      }
      this.pending.clear();
      this.proc = null;
    });
  }

  call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    if (!this.proc) {
      this.start();
    }
    const id = this.nextId++;
    const payload = JSON.stringify({ jsonrpc: '2.0', id, method, params });

    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (val) => resolve(val as T),
        reject,
      });
      this.proc!.stdin.write(`${payload}\n`, (err) => {
        if (err) {
          this.pending.delete(id);
          reject(err);
        }
      });
    });
  }

  stop(): void {
    if (this.proc) {
      this.proc.kill();
      this.proc = null;
    }
  }
}
