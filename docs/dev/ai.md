# AI: how a run works

Code: `crates/desk-ai`. Stand-ins and tests: `crates/desk-ai-check`.

## One run

```
app ──► Conductor ──► Provider ──► service
 ▲          │             │
 │          └── Link ◄────┘        every text, request and tool call passes the Link
 └── tools, news, events, transcript
```

The app hands over a `Plan` (model, effort, instructions, limits) and a `Host` (tools, news, callbacks) and gets a `Run`
with `pause`, `go_on`, `take_over`, `hand_back`, `say`, `decide`, `set_limits`, `stop`. A run has exactly one end, a `StopCause`. It has an
explanation in the languages of the app and maps to the `AiState` of the project.

What concerns the user is implemented once, in `link.rs`, for all services:

| | |
|---|---|
| Pause, taking over | the next tool call waits, and so does the next request; what is running is finished |
| Question | the tool `ask_user`; the next message of the user is the answer, and so is a step the user takes in the app instead (D-128). While the app itself asks something, the question is not put (`Host::asking`, [questions.md](questions.md)) |
| Wish | a tool can ask the user to agree to one command (`Call::wish`); only `decide` answers it, a message does not |
| Message | goes to the model with the next tool result, or begins another turn |
| News | what the user changed is appended to the next tool result; the app supplies the words |
| Turn | `Host::turn` tells when the model begins an answer and has read everything handed out before. Two calls in one answer rest on the same picture, so news in the result of the first do not count for the second |
| Limits | from 80 % on the AI is told once; checked before each request and each tool call; an answer is only allowed to become as long as the rest of the money lasts |
| Model | the name in each answer is compared with the one chosen; another one ends the run |
| Transcript | one JSON object per line, cleaned of keys; a run is continued from it |

The app writes the transcript into the project. For the network services it contains the messages exactly as sent, because
Claude's thinking is only valid if every byte before it is unchanged. Claude Code is told to keep nothing, so a run that goes on
there after the app was closed or the run was stopped is told again in words from the transcript. A pause does not need that: the
program stays. The same happens with every service if the model, the service, the instructions or the tools are others than before
(a new version of the app).

## In the app

`crates/desk-app/src/ai`:

| | |
|---|---|
| `services.rs` | connections as kept in the settings, without keys; from there to a `Provider` |
| `access.rs` | setting up: check a connection (nothing of a project is sent), try a model, keys. A key goes into the key store of the system together with the address it was entered for; at another address it is not used. No method gives it out |
| `consent.rs` | what would go where; `ai.start` and `ai.resume` refuse with the code `consent` until the person at this computer has agreed in this project to this recipient, this address and every kind of data. Checked again in the step that records the run, and after every change: taking the agreement back ends the run |
| `agreements.rs` | which agreements were given here. The entry in the project is a record and travels with the file; it counts only if `agreements.json` in the data folder of the app holds its random mark together with the seal of the project at that step (`Store::seal`). The file holds neither names nor recipients |
| `words.rs` | texts out of data files on their way to an AI: a solvent from the table in `solvents.rs`, a nucleus, the name of a version, or nothing. New text from a file needs its word here; `tests/ai_words.rs` marks every text field and looks for the marks |
| `visitors.rs` | programs from outside. Off until switched on in the settings; then such a program is asked about in each project (`consent.give` with the address `MCP`), its steps carry the name `mcp:<name>`, and the interface marks them as not isolated. What was delivered counts as read, because these programs do not tell when their model begins an answer. While an AI of the app works, they only look |
| `blind.rs` | the case without the reasons an AI gave, for the reviewer |
| `runs.rs` | one run at a time, solver or reviewer (`ai.review`). A reviewer gets the conclusion as one sentence, sees data and entries but no reasons and no record, asks nobody and can only record its verdict. The entity `AiRun` is written by the app when the state changes; use of tokens in between is only in the transcript, from which it is read after a crash |
| `tools.rs`, `describe.rs`, `strategy.rs` | the tools, their words, the instructions. Units and digits come from `scale.rs`, what a peak of a mass or infrared spectrum fits from `hints.rs`, so that the AI reads what the person reads |
| `methods.rs` | `ai.check`, `ai.try`, `ai.service.set`, `ai.service.remove`, `ai.key.set`, `ai.key.remove`, `ai.needs`, `ai.start`, `ai.resume`, `ai.pause`, `ai.go_on`, `ai.take_over`, `ai.hand_back`, `ai.say`, `ai.decide`, `ai.limits`, `ai.stop`, `ai.review`, `ai.going`, `ai.transcript`, `ai.call`, `ai.instructions`, `ai.visitors`, `ai.visitor.decline`, `ai.outside`; events `{ event: "ai", run, news }` and `{ event: "visitor", visitor }` |

The core admits an AI to a project when its run begins (`Guard::saw`) and turns it away when the run ends (`Guard::leave`), so a
slow tool that outlives its run changes nothing, also not in a project opened meanwhile. Closing a project interrupts its run and
waits for it; `AiRun::told` is the last step the AI was told about, and what others changed after it is told first when the run
goes on.

## Services

**Claude API** (`provider/anthropic.rs`): one endpoint, streamed. The same client speaks to servers that offer this interface
for other models, such as Ollama. That way is better than the chat interface there, because pictures can be part of a tool
result.

**Interface of OpenAI** (`provider/openai.rs`): requests use what every dialect knows, answers are read generously. `probe` finds
out with two tiny requests whether a model calls tools and sees pictures. OpenAI's newest models offer tools only through
another interface (Responses), which is not supported yet.

**Claude Code** (`provider/claude_code`): the installation of the user, unmodified, as a subprocess. It reports to the app through
the bridge below. Before anything is sent, its list of tools is compared with ours.

| Switch | Why |
|---|---|
| `--tools ""`, `--strict-mcp-config`, `--disable-slash-commands`, `--no-chrome` | no shell, no files, no web, no foreign servers, no skills |
| `--setting-sources ""` | no settings of the user; `user` if the sign-in is defined there (key helper, cloud service), so that no way to sign in is closed |
| `disableAllHooks`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS`, `…_AUTO_MEMORY`, `…_ARTIFACT`, `ENABLE_CLAUDEAI_MCP_SERVERS` | nothing of the user's own setup acts or is read |
| `switchModelsOnFlag: false`, `CLAUDE_CODE_DISABLE_REFUSAL_FALLBACK`, `…_MODEL_ACCESS_FALLBACK` | no other model after a refusal |
| `MCP_TOOL_TIMEOUT`, `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` | a paused run waits as long as it takes |
| instructions, tools and settings in files | other users can read a command line, and Windows limits its length |
| `--no-session-persistence` | it would keep each conversation for 30 days below the folder of the account, with the pictures as files, and tell the model the path of each picture, with the name of the account in it. The price: `--resume` finds nothing |
| an empty folder with a neutral name | Claude Code tells the model where it works. On Windows it lies in `ProgramData`, because the temporary folder there is inside that of the account |

`--bare` would do much of this at once but shuts out subscriptions.

What Claude Code adds and no switch removes: platform, shell and version of the system, date and that folder (seen in its requests),
and the mail address of the account (seen by a reviewer in its transcripts, not in a request). `Needs::adds` says it where people agree, and the help article *Working with an AI* repeats it. Look at a request again
when the oldest supported version changes (`claude_code_itself.rs`, `no_place_on_this_computer…`).

## Tools for others: the bridge

```
Claude Code, Claude Desktop, …  ⇄  ailsa-desk-core mcp  ⇄  the running app
          MCP over stdio                 lines of JSON over a local socket
```

The bridge speaks both generations of the Model Context Protocol (2026-07-28, and `initialize` up to 2025-11-25). It stays when
the app is closed and announces the tools when the app comes back. The socket belongs to the user alone (mode 0600 in a folder
with 0700; on Windows a pipe for its owner). Runs of the app have a pass that is valid for the run; everyone else is a visitor
whom the user has to admit (`Reception`).

    claude mcp add --transport stdio --scope user ailsa-desk -- /path/to/ailsa-desk-core mcp --data DIR

## Another service

Implement `Provider` and `Session`. Translate only: give texts, use and tool calls to the `Link`, ask `before_request` before
each request, wait for `stopped` beside everything else, and give each failure its `StopCause`. Then run the cases in
`crates/desk-ai-check/tests/network.rs` with it.

## Asking before a decision of a person is changed

The molecular formula is not among these: an AI that was given one cannot change it, with or without agreement (D-129).

The core refuses such a command with `human_decision` and keeps the changes it would have made (`Desk::objected`).
`desk-app/src/ai/wish.rs` puts them into words, `Wish` carries them with the reason to the window, and the same command goes
through once if the person agrees. Tell a new kind of entry there how it is called and what it says.
What a person removed is recognised by its place, and atoms without a shift by their number (`desk-core/src/removed.rs`): one by one it is
asked about, searches and proposals leave it out and name it in their answer.

## Tests

- `network.rs`, `conductor.rs`: against a scripted service, every ending, streams cut at every place.
- `claude_code.rs`: against `fake-claude`, on all systems.
- `claude_code_itself.rs`: the installed Claude Code against the scripted service, with decoys, without an account. Listed as
  ignored where it is not installed. Worth running daily, because Claude Code changes daily.
- `review.rs`: a wrong structure is put forward; what the reviewer is shown refutes it, and its verdict reaches the report.
- `app.rs`: runs through the whole app: consent, project, record, wish, pause, kill and restart, change of service, Claude Code
  through the bridge.
- `mcp.rs`: the bridge as a program. `tools/check-mcp.py` compares its messages with the official schemas.
- `examples/live.rs`: a small task for a real service.
- `examples/delay.rs`: where the time goes before the first request: disk, SQLite, `localhost`, certificates, key store. Asks no AI.
- `ui/dev/ai-live.mjs`, `ui/dev/talk-live.mjs`, `ui/dev/visit-live.mjs`: the whole core with the installed Claude Code on made-up
  data, as solver, as reviewer, with a person who speaks and takes over in the middle, and as a program from outside.
- `ui/dev/review-live.mjs`: a real model against a wrong structure for the example. Says whether it found the mistake. `ui/dev/access.mjs` and `ui/dev/outside.mjs` take pictures of the interface.
