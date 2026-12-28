/** The core as a child process, and its orderly end. */
import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { FrameReader, lengthOf } from "./frames.ts";

export interface CoreListener {
  frame(frame: Uint8Array<ArrayBuffer>): void;
  /** What the core writes for developers. */
  said(text: string): void;
  /** It has ended without being asked to, or never started. */
  lost(reason: string): void;
}

export class Core {
  private readonly process: ChildProcessWithoutNullStreams;
  private readonly over: Promise<void>;
  private leaving = false;
  private gone = false;

  constructor(program: string, args: readonly string[], env: NodeJS.ProcessEnv, listener: CoreListener) {
    this.process = spawn(program, args, { env, stdio: "pipe", windowsHide: true });
    const reader = new FrameReader(frame => listener.frame(frame));
    this.over = new Promise(done => {
      const end = (reason: string) => {
        if (this.gone) return;
        this.gone = true;
        done();
        if (!this.leaving) listener.lost(reason);
      };
      this.process.on("error", e => end(e.message));
      this.process.on("exit", (code, signal) => end(signal ? `ended by ${signal}` : `ended with code ${code}`));
    });
    this.process.stdout.on("data", (chunk: Buffer) => {
      try {
        reader.take(chunk);
      } catch (e) {
        listener.said(`${e}\n`);
        this.process.kill();
      }
    });
    this.process.stderr.setEncoding("utf8").on("data", (text: string) => listener.said(text));
    // Writing to a core that has just died is reported by its end, not here.
    this.process.stdin.on("error", () => {});
  }

  send(frame: Uint8Array): void {
    if (this.gone || this.leaving) return;
    this.process.stdin.write(lengthOf(frame));
    this.process.stdin.write(frame);
  }

  /**
   * Closes the way in and waits: the core then writes the user's file and notes that it ended well. Only one that does not
   * finish in time is stopped by force.
   */
  async end(patience = 10_000): Promise<void> {
    if (!this.leaving) {
      this.leaving = true;
      this.process.stdin.end();
    }
    let timer: NodeJS.Timeout | undefined;
    const late = new Promise<"late">(done => {
      timer = setTimeout(done, patience, "late");
    });
    if ((await Promise.race([this.over, late])) === "late") {
      this.process.kill("SIGKILL");
      await this.over;
    }
    clearTimeout(timer);
  }
}
