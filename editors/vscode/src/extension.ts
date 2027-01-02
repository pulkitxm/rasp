import {
  commands,
  env,
  EventEmitter,
  type ExtensionContext,
  LogLevel,
  type LogOutputChannel,
  Uri,
  window,
  workspace,
} from "vscode";
import { CloseAction, LanguageClient, State } from "vscode-languageclient/node";

const INSTALL_GUIDE = "https://rasp.pulkit.page/docs/";

const log = window.createOutputChannel("rasp", { log: true });
const levels = new EventEmitter<LogLevel>();
const messages: LogOutputChannel = Object.create(log, {
  logLevel: { get: level },
  onDidChangeLogLevel: { value: levels.event },
  trace: { value: (message: string) => log.info(message) },
});
let client: LanguageClient | undefined;
let last: Promise<void> = Promise.resolve();
let giveUp = () => {};

export function activate(context: ExtensionContext): Promise<void> {
  context.subscriptions.push(
    log,
    levels,
    commands.registerCommand("rasp.restart", restart),
    commands.registerCommand("rasp.showLog", () => log.show()),
    workspace.onDidChangeConfiguration((event) =>
      event.affectsConfiguration("rasp.path") ? restart() : undefined,
    ),
    workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration("rasp.trace.server")) {
        levels.fire(level());
      }
    }),
  );
  return restart();
}

export function deactivate(): Promise<void> {
  giveUp();
  return next(stop);
}

function level(): LogLevel {
  const asked = workspace.getConfiguration("rasp").get("trace.server", "off");
  return asked === "off" ? LogLevel.Info : LogLevel.Trace;
}

function restart(): Promise<void> {
  giveUp();
  return next(async () => {
    await stop();
    await start();
  });
}

function next(step: () => Promise<void>): Promise<void> {
  last = last.then(step, step);
  return last;
}

async function start(): Promise<void> {
  const command = workspace.getConfiguration("rasp").get("path", "rasp");
  let isReady = false;
  const started: LanguageClient = new LanguageClient(
    "rasp",
    "rasp",
    { command, args: ["lsp"] },
    {
      documentSelector: [{ scheme: "file" }, { scheme: "untitled" }],
      outputChannel: log,
      traceOutputChannel: messages,
      initializationFailedHandler: () => false,
      errorHandler: {
        error: (...failure) => usual.error(...failure),
        closed: () =>
          isReady && client === started
            ? usual.closed()
            : { action: CloseAction.DoNotRestart, handled: true },
      },
    },
  );
  const usual = started.createDefaultErrorHandler();
  client = started;
  const isGivenUp = new Promise<void>((resolve) => {
    giveUp = resolve;
  });
  try {
    await Promise.race([started.start(), isGivenUp]);
    isReady = started.state === State.Running;
  } catch (error) {
    client = undefined;
    log.error(String(error));
    void explain(command);
  }
}

async function stop(): Promise<void> {
  const running = client;
  client = undefined;
  try {
    if (running?.state === State.Running) {
      await running.stop();
    }
    running?.serverProcess?.kill();
    await running?.dispose();
  } catch (error) {
    log.warn(String(error));
  }
}

async function explain(command: string): Promise<void> {
  const install = "Install rasp";
  const settings = "Set the path";
  const choice = await window.showErrorMessage(
    `rasp could not start "${command} lsp". Install rasp, or set rasp.path to the program.`,
    install,
    settings,
  );
  if (choice === install) {
    await env.openExternal(Uri.parse(INSTALL_GUIDE));
  } else if (choice === settings) {
    await commands.executeCommand("workbench.action.openSettings", "rasp.path");
  }
}
