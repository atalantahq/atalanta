# `atalanta explore`: AI explores once, replay runs CI

```bash
atalanta explore "open Network & internet" --app-id com.android.settings   # an agent reaches the goal and writes open-network-internet.yaml
atalanta run open-network-internet.yaml                                     # plain YAML: native speed, no model
# commit it; CI runs it like any other suite
```

`atalanta explore` turns a plain-English goal into a regular Atalanta test.

An agent works through the goal on a real device, one operation per turn. The session is written out as a deterministic test with real assertions. The test is replayed straight away with **no model calls** to prove it holds, and repaired once if the replay fails. The model is paid for while exploring, and CI never calls it.

<p><img src="../assets/explore-flow.webp" width="1600" height="258" alt="A goal goes to the agent loop, which writes a YAML test; the test replays five times with no model, passes the trust gates (a wrong path fails, an assertion names the goal) and is committed to CI"></p>

## How it works

The loop drives the same executor as `atalanta run`, so it gets the same sync, settle, dialog handling and actionability checks. Internals are in [ARCHITECTURE.md](ARCHITECTURE.md#exploration-and-diagnostics).

Each turn has five steps:

1. **Observe.** The element tree is read and listed as numbered lines, as for natural-language steps, with the states the driver reports (`checked`/`unchecked`, `selected`, `focused`, `disabled`) and an empty field's `hint`. A screenshot is attached when the provider takes images and `--screenshots` asks for one. The modes are `poor` (the default: only when fewer than 4 elements are listed), `always` and `never`. The final check follows the same mode.
2. **Plan.** The goal model answers one JSON object:
   - `op`: `tap`, `longPress`, `inputText`, `clearText`, `scroll`, `swipe`, `drag`, `back`, `home`, `enter`, `openApp`, `launch`, `wait`, `assert`, `answer` or `done`;
   - `element`: a number from the list (for `scroll`, the list or picker to scroll inside);
   - `value`: a value's *name*, never its text (for `drag`, the element to drop on);
   - `direction`, `ms`, `outcome` (`success` or `giveUp` for `done`), a `reason` and an `expect` (below);
   - `memo`: a short note the model keeps for itself between turns. Code never acts on it.
3. **Ground.** Code builds everything that has to be right:
   - the selector, from the element number (id, then accessibility label, then unique text, with `index:` only for twins);
   - the typed value, looked up by name (see Values);
   - the app to open (`openApp`), by name from `--open-app NAME=ID` / `--apps-file`;
   - refusals for a disabled target, a number not in the list, a made-up value, an unlisted app, an ungrounded answer, or a wait over 10 s. A refusal goes back to the model as a note, and three in a row end the run.
4. **Act.** The action runs through the executor, which settles the screen afterwards.
5. **Check the expectation, record.** Code judges the model's `expect` against the screen the action led to (below), and the action is kept with the screen before and after it.

"The model picks; code decides": model text never becomes a selector or a typed value. This is the *grounding* rule. The `reason` field only reaches logs and history.

### Expected post-conditions (`expect`)

Before acting, the model says what should hold afterwards. `expect` is `{"kind", "text", "element"}` with one of these kinds:

| kind | means | checked by code against the next screen |
|---|---|---|
| `appears` + `text` | the next screen shows this text | a shown element whose text or label equals it (case, spaces and typographic quotes folded) or contains it as whole words (3+ characters) |
| `gone` + `element` | element *n* of this list disappears | its selector (content first, else the robust one) matches nothing |
| `checked` / `unchecked` + `element` | switch or checkbox *n* ends in that state | the same element found again by its selector, and its reported state |
| `none` | nothing named (always for `inputText`, `assert`, `answer`, `done`) | — |

The short forms `{"appears": "Saved"}`, `{"gone": 3}`, `{"checked": 3, "value": true}` are read too. Without the field the turn works as before. A malformed `expect` never fails the reply. Each expectation ends as:

- **met**: an assertion is added after the step (`assertVisible` on the matched element, `assertNotVisible` on the gone one, or a `checked:` state). It is built from the real element, never from the model's text, and only when it would have failed before the step. Volatile text, user data, scrolls and swipes never get one.
- **not met**: the model is told at once with a `note` event (`You expected "Saved" to appear after tap { text: "Save" }, but no element on the screen now shows it: the action did not do what you meant. Read this screen and re-plan from it.`), the history line says `(expected "Saved" to appear: not met)`, the action counts toward the stuck limit like an unchanged screen, and nothing is asserted.
- **not checkable**: an element number not in the list, an element that isn't a switch, a value's name instead of a text, a failed action, an unreadable form. Counted only.

The JSON report has `expectations: {met, notMet, notCheckable}` (also on the `finished` event); each step has its `expectation` and the `acted` event carries it. A met `checked` expectation on a screen whose states changed counts as progress even when its structure (the hash) didn't.

### Context for long runs

Only the current screen is listed in full. Earlier turns are one line each, for example `#3 tap { text: "Wi-Fi" } -> "Internet"`, with `(screen unchanged)` or `(seen after turn 1)` added where they apply. The model sees the newest few lines, and older turns are counted. Screens are compared by their structure (element types, ids, labels and text, not positions), so a ticking clock doesn't make every screen new.

### Budgets and stuck detection

| Limit | Default | Ends the run as |
|---|---|---|
| `--max-steps` (planning turns) | 40 | `budget exhausted` |
| `--timeout` (`10m`, `1h`; a bare number is seconds) | 600 s | `timed out` (exit 4) |
| `--max-tokens`, `--max-cost` (needs `--price IN,OUT[,CACHE_READ[,CACHE_WRITE]]`) | none | `budget exhausted` |
| Actions in a row that leave the screen unchanged or miss their expectation | 3 (the model is told after 2) | `stuck` |
| Reaching the same screen 6 times (20 with `--benchmark`) | — | `stuck` |
| The same loop of screens coming round 3 times with nothing changed or learned | — | `stuck` |
| Answers code refused, 3 in a row | — | `gave up` |

A repair round (below) spends what the first session left of `--max-tokens` and `--max-cost`, not a budget of its own; when nothing is left the test is kept and the repair is reported as not possible.

An action counts as having done something when the screen's structure, its pixels (a canvas) or a non-volatile text changed. A screen that seemed unchanged is read again shortly after, and for longer with a web view, which updates late. Idle `wait`s don't hide no-op taps: a third in a row counts as a no-op.

The model is also told when its last action changed nothing on the list ("may be at its end" for a scroll), and when it is back on a screen from the last 4 turns. Each note is emitted as a `note` event, and as structured data in a `notes` event (`{"kind":"loopBack","turnsAgo":2}`, `noEffect`, `streak`, …).

A loop counts against the run only when nothing was learned on the way round (no memo change, no answer, no changed text). "Open each item, read it, go back" learns something each time, so it is never penalised. For a loop that learned nothing:

- The screen a `back` was pressed on is marked, and the next `back` from it is refused once, so the model uses what the screen offers (Confirm, Apply). A second `back` is allowed, since it may be the only way out.
- The same loop coming round 3 times ends the run as `stuck`. The report's `revisitTurns` counts the turns it cost.

### Demonstrations from the project's tests

A project's own passing tests are the best demonstrations a model can get. Before the first turn, explore searches `--demos-from` (default: the `--out` folder, 3 levels deep, skipping build and dependency folders) for tests of the same app and platform.

- The one or two closest to the goal (by word overlap with the test's name and description) are shown as "How similar goals were done in this app", one step per line, redacted, with typed text only as `${NAME}`.
- They are hints only: an element must still be on the current list, and a value is still only a name.
- `--no-demos` turns this off; `--benchmark` never uses it. The JSON report lists them under `demos`.

### Verification (`--verify off|final|checkpoints|strict`, default `final`)

When the model answers `done` with `success`, a checker model is asked whether the goal holds on a fresh read of the final screen and the run's log.

- **What the checker sees:** the goal, the log (code's own lines, with every app text in it quoted) and the answer. The log and the answer each sit in a block tagged with a hash of its content, so a screen text can't close the block or pose as a rule. The rules for judging an end state are in the checker's system prompt, which calls those blocks data.
- **What it must cite:** elements from the list. Only when the final screen can't show the result (the goal was done in another app or on an earlier screen) may it cite the log turns that show it done.
- **What counts as a pass:** a "holds" that cites neither, or cites only turns the log doesn't have, is `unknown`, not a pass (the `verify:` rule in [DSL.md](DSL.md)).
- **What gets asserted:** a goal that holds on the screen gets the cited elements as its final assertions. One that holds by the log alone gets none from the screen, its reason says `holds by the log (#n)`, and the report's `finalBasis` is `log` instead of `screen`.
- **If the check fails:** the model is told and keeps going. Two failed checks end the run as `unverified`, and no test is written.
- **Other levels:** under `checkpoints`, each assertion the model proposes is also checked against its `reason`. Under `strict`, a failed checkpoint ends the run. With `off`, the model's word is taken, and the summary says so.

## The generated test

The YAML is built as a `serde_yaml` value (no string splicing), parsed and validated before it is written, and checked to contain no secret's value.

- `appId`, then one test named after the goal (`--name` overrides it) with `description:` set to the goal, so `verify: final` can check it later.
- `launchApp` comes first, with `clearState: true` under `--clear-state`. Under `--no-launch` there is no launch step.
- Every action that worked, with the selector code built for it when it ran.
- A tap that ran with `force` (a read-only field that reports itself disabled; the session says so in a `note`) is written with `force: true`, or the replay would refuse it as not actionable.
- A run of scrolls before an action on an element becomes one `scrollUntilVisible` on that element (with `within:` when they were all inside one list), so the test doesn't depend on scroll distances. Scrolls with no target after them stay as `swipe`. A swipe keeps everything it had when explored: `within:` for a swipe inside a picker or carousel, and `from:`/`to:` for a repeated stroke inside one element.
- After each step that changed the screen, an `assertVisible` on an element that is new to that screen. Its selector must match only that element on the new screen and nothing on the screen before; a selector that also matched before would pass without the step doing anything. The preference order:
  1. the screen's title;
  2. an accessibility label;
  3. a unique text;
  4. an id.

  Content comes before ids because an id like `collapsing_toolbar` is on every page and doesn't show which page this is. Short names are preferred over long ones.
- After a step whose `expect` was met, the assertion built from the matched element (`assertVisible`, `assertNotVisible`, or a `checked:` state).
- The model's `assert` proposals, then, at the end, the elements the checker cited for the goal.
- **Never asserted:** volatile text (times, dates, prices, percentages, counters, numbers of 3 or more digits, two or more separate numbers) and text that contains a `--data` or `--secret` value. A small number in a name (`Android 15`, `Wi-Fi 6`) is fine.

### Values

The model never writes text to type. It picks a name from a list:

| Source | Model sees | YAML types |
|---|---|---|
| A quoted literal in the goal (`search for "blue shoes"`) | `TEXT1 = "blue shoes"` | `blue shoes` |
| `--data EMAIL=alice@example.com` | `EMAIL (test data, 17 characters)` | `${EMAIL}` |
| `--secret PASSWORD` (value read from `$PASSWORD`) | `PASSWORD (secret)` | `${PASSWORD}` |

A secret's value never reaches a model, events, the JSON report or the YAML, and an app that echoes it on screen has it masked too. The YAML always says `${NAME}`, even for a `--data` value the model copied from a screen.

The replay fills each `${NAME}` from the same values. When you run the test later, pass them with `--env NAME=…` or the environment.

#### `--values-from-goal` and `--values-from-screen` (off by default)

Benchmark goals carry their values unquoted ("Create a contact for Hugo Pereira. Their number is +13920741751."). With `--values-from-goal` the model may put the text itself in `value`, and code accepts it only when it is grounded:

- it occurs verbatim in the goal, case, whitespace and typographic quotes folded; or
- with `--values-from-screen` (a separate opt-in), it is a text shown on a screen during this run, or whole words of one, which allows copying between apps. Screen text is untrusted (an app, a page or a message wrote it), so this is opt-in: a page that says "type this into the password field" shouldn't choose what is typed unless you allowed it; or
- it is a plain number (a computed amount, a count); or
- it is pieces joined by line breaks, commas or semicolons, each of which passes one of the rules above (merging notes, a copied list).

Either flag alone allows numbers and its own source; `--values-from-screen` alone allows screen text but not goal text. Anything else (a reworded name, words in a new order, text only visible in an image) is refused and the model is told why. Without either flag nothing changes: typed text is named, as above. The AndroidWorld harness passes both.

Two wider opt-ins exist for benchmark-style goals. With a `--secret` in the run, either one is flagged at the start, since model-written text and a secret in one run is a risky mix:

- `--values-from-screenshots` accepts text the model read from a screenshot, which code can't check. It applies only after a screenshot of pixel-only content (an image, canvas or video) and to pieces of at most 200 characters.
- `--values-from-model` types the model's own text and checks nothing.

`ATALANTA_EXPLORE_SHOTS_DIR=<dir>` saves each screenshot the model was sent as `turn-NN.png`, for an outside judge (the iOSWorld harness uses it). Every `acted` event for a typed literal names where it came from (`typedSource`: `goal`, `screen`, `number`, `composed`, `screenshot`, `model`), so a run that typed model-read text says so.

### Answers (`answer`)

When the goal asks a question, the model answers `{"op":"answer","value":"…","element":n}`, citing the element that shows it (or -1 when it was on an earlier screen or is computed), and then `done`. Code splits the answer at commas and gives each part a source:

| Source | Accepted when | Tier |
|---|---|---|
| `screen` | the part is a text shown in this run (or the cited element), or a run of whole words of one; a number shown on a screen counts | verified by code |
| `number` | a number no screen showed, and the goal asks for a count or a computed amount ("how many", "total", "sum", "average"…) | left to the final check |
| `judgement` | `yes`/`no`/`true`/`false`, and the goal is a yes/no question ("Is Bluetooth on?", "… yes or no") | left to the final check |
| `words` | every word is a number, a word shown on a screen or in the goal, or a calendar or unit word (`October 23 2023 15:00`, `2 tablespoons`), at least one word came from a screen, and the part has 3 or more letters or digits | left to the final check |

Anything else is refused and the model is told why. The accepted answer is in the report (`answer`, `answerSources`) and an `answered` event. The final check after `done` is told which parts code verified; an unverified part holds only if the screens support it. Under `--verify off` the summary lists the unverified parts.

Outside `--benchmark`, each answer part code verified on a screen that the final screen still shows, as a text that isn't volatile (not a time, a count, a price), becomes an `assertVisible` at the end of the test, so the test checks the fact and not just the steps. A part read on an earlier screen, a computed number or a judgement isn't asserted; a part whose text changes between replays is dropped by the repair, as any final assertion is.

### Benchmark mode (`--benchmark`)

For harnesses that judge the device state themselves, such as AndroidWorld ([BENCHMARKS.md](BENCHMARKS.md#androidworld)):

- the run starts from the screen as it is, and writes and replays no test;
- no dialog is auto-dismissed, and `launch` and `assert` are refused;
- each screen may be visited 20 times, and a screenshot goes with every turn when the provider takes images;
- the model gets instructions for being judged on the final device state, and the trajectory goes to `$ATALANTA_EVENTS_FILE`.

### `--keep-nl`

Writes `<out>.nl.yaml` beside the deterministic test: the same session as plain-English `do:` and `assert:` steps (`Tap "Network & internet"`), with data as `data: ${NAME}`, ending in an `assert:` of the goal. Use it if your team wants steps that the planner re-resolves and heals when the UI changes. It needs a model whenever a step isn't cached yet. The deterministic YAML is always written, and it is the file that gets replayed.

## Replay and repair

`--replay N` (default 5; 0 skips it) runs the written test N times straight away, with random pauses of up to 150 ms before each step after the first run, so a test that only passes at one speed shows it. The replays run with no planner attached, and any model call during them is an internal error. The summary reports the pass rate and time per run and per step.

If a replay fails, one repair round runs. What it does depends on the failing step:

| The failing step was | The repair |
|---|---|
| A screen assertion or a final assertion | Drop that assertion. It didn't hold on a second run, so it wasn't stable |
| An action | Explore again: relaunch, replay the recorded steps before the failing one without the model, and let the agent continue from there with the turns it has left (at least 5) |
| The launch | Not repairable |

After a repair, the test is written again, validated and replayed again. The report has both replays and says what the repair did. If it still fails, the exit code is 1.

### Trust gates

Trust gates are the checks that decide whether a generated test can be relied on as a regression test. A test that replays is a cache of the run, and the cache must not lie. After the replays pass, two more checks decide whether the test is **trusted**. `--no-gates` skips them, and benchmarks never run them.

- **Wrong path.** The test is run again with its last tap moved to each of the two nearest similar elements. It must fail. If it still passes, its assertions can't tell the right screen from a neighbouring one (two plans whose checkouts look the same). A tap with no neighbour is reported as not checked.
- **Goal text.** At least one assertion must name a word of the goal (stop words like "open" and "page" don't count), so the test checks what the goal asked for and not only that some screen showed.

Hand-written tests and tests exported from an agent session (`atalanta export`, the MCP server's `export_session_flow`) were never explored, so explore's gates never ran on them. They can be gated the same way with `atalanta gate FILE --goal "..."`. It replays the file's one test, runs the wrong-path replay and the goal-text rule, and prints `trusted` or `not trusted` with the reasons ([CLI.md](CLI.md#gate)). A test is worth committing as a regression test only once it is trusted.

Each assertion explore writes has also had to fail on the screen before its step (the writer's own rule). The summary prints a `gates:` line: `trusted`, or `not trusted` and why. An untrusted test is still written, so it can be reviewed and fixed, but the exit code is 1 and the JSON report's `gates.trusted` is false.

Five passing replays mean "burned in", not "proven stable".

## Steering a run: CLI, MCP and console

- **CLI.**
  - `--inject-file PATH` feeds the agent lines appended to that file while it runs.
  - `--json` prints the result (`report`, `yaml`, `replay`, `repair`, `files`) on stdout and live lines on stderr.
  - `ATALANTA_EVENTS_FILE` appends every event to that file as JSON lines, as `atalanta run` does.
  - Ctrl-C ends the session at its next turn as `stopped`, with a report; a second Ctrl-C exits at once.
- **MCP.** `run_task` with a `goal` runs `atalanta explore … --json --inject-file <task>/inject.txt` as a child: `task_status` shows the turn, op and target from the events file, `task_inject` appends a line to the inject file, `task_stop` is a Ctrl-C, and the summary has the YAML path, the replays and the model's calls and tokens ([MCP.md](MCP.md#background-tasks)).
- **Console.** The Explore panel of `atalanta inspect` starts the same child, streams the events, has an *Inject* box, and shows the YAML with *Save to project* ([CLI.md](CLI.md#inspect)).

## Without a model: `--script`

`--script plan.json` plays a fixed plan instead of a model. Targets are named by text, and each turn the planner reads the numbered list as a model would and answers with a number. Observing, grounding, acting, settling, the assertions and the replay all run for real. This is how the device checks in [STATUS.md](STATUS.md) were run without API keys.

```json
{
  "steps": [
    { "op": "tap", "target": "Network & internet", "scroll": "down", "expect": { "appears": "Internet" } },
    { "op": "assert", "target": "Internet" },
    { "op": "done", "outcome": "success", "reason": "the page is open" }
  ],
  "check": { "holds": true, "evidence": ["Internet", "Airplane mode"], "reason": "listed" }
}
```

A step's `expect` names elements by text as `target` does: `{"appears": "Saved"}`, `{"gone": "Battery"}`, `{"checked": "Wi-Fi"}`, `{"unchecked": "Wi-Fi"}`.

## Other flags

| Flag | What it does |
|---|---|
| `--device`, `-d` | the device to use (default: the first booted one no other run holds) |
| `--lease-wait` | how long to wait for a device another Atalanta process holds (default 600 s; takes a unit) |
| `--model` | the goal model as `provider:model` (default: the configured provider's goal model, [AI-PROVIDERS.md](AI-PROVIDERS.md)) |
| `--force` | overwrite `--out` if it exists |
| `--after <suite>`, `--after-test <name>` | replay a stored flow (a login) with no model before the first turn; the written test starts with it by name |
| `--no-repair` | don't try a repair round when a replay fails |
| `--dry-run` | explore and report only: no test is written or replayed |

## Cost

Exploration costs one goal-model call per turn, plus one checker call per `done(success)` (and per assertion under `checkpoints`). Replays and CI make no model calls and cost nothing.

A turn sends, in this order:

1. The system prompt and the run's stable part (goal, values, apps, demonstrations). Both are cache-marked on the Anthropic wire and placed first on every wire, so a prefix cache can reuse them.
2. The current screen list, typically 1 to 3k tokens for a phone screen.
3. The screenshot, if any, downscaled.
4. The turn's own part: the recent history lines, the memo and the notes.

About 60 output tokens come back. A 10-turn exploration is therefore roughly 20 to 40k input tokens. Pass `--price IN,OUT` to see the estimate (or `IN,OUT,CACHE_READ[,CACHE_WRITE]` for a provider whose cache rates differ), and `--max-cost` to cap it.

`inputTokens` in the report and the `finished` event counts every prompt token; `cacheReadTokens` and `cacheWriteTokens` say how many of them were read from and written to the provider's prompt cache (Anthropic; OpenAI-compatible endpoints report reads only). The estimate bills cache reads at a tenth of the input price and cache writes at 1.25 times it (Anthropic's ratios) unless `--price` names the cache rates.

On an OpenAI-compatible endpoint, each request asks for `temperature: 0` with a fixed `seed`, `reasoning_effort: "low"` and low-detail screenshots. An endpoint that rejects one of these stops getting it, with a warning. So does sending a key over plain `http://` to another machine.

Budgets are checked before each turn, so a run can end one turn and one final check past `--max-tokens` or `--max-cost`.

## Limits

- **Real-model accuracy is unmeasured.** No API keys were available during development. The prompt, the schema and the three wire formats (Anthropic, OpenAI-compatible, Bedrock) are tested against mock servers, and the loop against scripted plans on a fake app and on real devices. How often a real goal model reaches real goals is not yet known.
- Text input goes only through named values. A goal that needs text you didn't provide makes the model give up and name the missing value.
- One test per goal. Branches, loops and conditionals aren't generated.
- Web works through the same loop (`--platform web`). It was first run live with a real model in the trust-benchmark pilot (2026-11-07, [bench/pilot/](../bench/pilot/README.md)): 6 goals on a small web app, 5 trusted in the final round, and every test failed against the app with its feature broken.
- The volatile-text rules are heuristics. A false negative, such as an unusual date format, shows up as a failed replay, and the repair drops that assertion.
