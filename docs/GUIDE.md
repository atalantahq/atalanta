# Guide

How Atalanta waits, selects, retries, shards and reports, and the settings that control it. The command reference is [CLI.md](CLI.md); the suite format is [DSL.md](DSL.md) and [DSL-REFERENCE.md](DSL-REFERENCE.md).

## Fast Android trees

On Android, Atalanta pushes a small UI-tree server to the device (no APK) instead of running `uiautomator dump` for every screen read. On an API 34 emulator a dump drops from about 2 s to about 3 ms, and a two-test suite from 69 s to 3.7 s. On any problem Atalanta falls back to `uiautomator dump`. Set `ATALANTA_ANDROID_TREE_SERVER=0` to turn the server off.

## Test dependencies, resets and impact selection

```yaml
config:
  reset:
    strategy: reinstall        # clear (default) | reinstall | snapshot
    appPath: ./app-debug.apk   # for reinstall; snapshot: <name> for emulator snapshots
tests:
  - name: Log in
    steps: [...]
  - name: Checkout
    dependsOn: [Log in]        # runs right after "Log in", same device; skipped if it fails
    steps: [...]
```

`--changed-since <ref>` reads `atalanta-impact.yaml`, which maps `tests:` and `flows:` to path patterns. It runs:

- the tests the changed files can affect;
- tests that failed or flaked recently;
- tests that are new, or have not run in a week.

A change to a manifest, plist, resource, build file or suite runs everything.

The changed files are what the branch changed since it forked from `<ref>` (`<ref>...HEAD`, the merge base), plus uncommitted edits and untracked files. They are taken from the repository root whatever your `diff.relative` says. A shallow CI clone has no merge base, so use `fetch-depth: 0` on `actions/checkout`.

- **Unmapped tests:** a test that nothing maps (no `tests:` entry, no mapped flow) **runs**. `impact: { unmapped: skip }` in the map leaves it to the history rules instead.
- **Empty selection:** an empty selection passes. `--fail-if-none` makes it exit 2. It counts only what git and the map select, not the history picks, so every shard of a sharded run decides alike.
- **Patterns:** `*`, `?`, `**`, `{a,b}`, a directory, or a bare file name. `[` and `]` are literal (`app/[id].tsx`), and a leading `./` is ignored.

```yaml
# atalanta-impact.yaml
impact:
  unmapped: run          # run (default) | skip
tests:
  Log in: [src/auth/]
flows:
  checkout_flow: ["src/cart/**", "app/[id].tsx"]
runAll: [config/flags.json]
```

## Rust-native performance

Atalanta is a static binary with no runtime dependencies: no JVM, no garbage collector, no `node_modules`. `atalanta --version` and `validate` finish in under 20 ms (measured 2026-10-25). Device start-up is separate. The first iOS run builds WebDriverAgent, which takes about a minute once per Xcode version, and launching an app takes about a second on an Android emulator.

## Built-in flakiness tolerance

Reports and history are under [Flakiness, reports and healing](#flakiness-reports-and-healing).

- **Waiting:** every interaction waits for its element, and every assertion waits for its condition (an element to go, text to settle). The default timeout is configurable, and `timeoutMs` overrides it per step.
- **Flaky label:** a test that passes only on retry is reported as **FLAKY**, not passed. `atalanta-history.json` tracks each test's recent outcomes and flip rate.
- **Healing:** a self-healed selector is always reported with the element it chose. A heal never passes silently, and an ambiguous heal is refused.
- **Driver layer:** it adds retry policies with exponential backoff, and circuit breakers that stop cascading failures when a device becomes unresponsive.

## Parallel-first execution

`--parallel N` runs across up to N booted devices on the local host.

<p><img src="../assets/parallel-runs.webp" width="1600" height="901" alt="Tests queued longest first go through the scheduler to three devices; a failed test is retried on another device, a fourth device is quarantined, and below, three CI jobs run --shard 1/3, 2/3 and 3/3 balanced by past durations"></p>

The scheduler works as follows:

- Work goes through one queue, longest tests first.
- A failed test is retried on a **different** device, so a flaky test and a bad device can be told apart.
- Retries share a run-wide budget.
- A device that keeps failing for infrastructure reasons is quarantined and re-probed until it recovers.
- Devices are leased across processes, so two runs, or a run and an MCP agent, on one host never drive the same device (see "What a lease covers" below).

```bash
atalanta run tests/app.yaml --parallel 4
atalanta run tests/app.yaml --shard 1/3                       # CI shard 1 of 3 (1-based)
atalanta run tests/app.yaml --shard 1/3 --shard-timings junit-reports/   # balanced by durations
atalanta shard-plan tests/app.yaml --total 3                  # every shard's tests, no devices
```

`--shard M/N` is 1-based, like Playwright, jest and nextest.

`--shard-timings` takes any of these:

- an `atalanta-history.json`, or a folder holding one;
- a JUnit XML report;
- a folder of JUnit reports.

Rules for timing files:

- Failed and skipped cases do not count.
- Every shard must get the same file. It is read once, and a file that can't be read fails the run (exit 2).

Each shard prints `Shard 2/3: 13 of 40 tests; plan=<fingerprint>`. Shards that agree on the partition print the same fingerprint. `atalanta shard-plan` prints it too; give it the same `--tags`, `--filter`, `--env` and `--set` as the run. History-based selection (`--last-failed`, and the "failed recently / new / stale" part of `--changed-since`) is applied after sharding, so the shard that owns a test runs it.

On the web, `--parallel N` gives N independent browsers, the devices `web-0` … `web-{N-1}`
(one browser is the device `web`), each with its own cookies, storage, cache and mocks. By default
they are N browser contexts in one Chrome process (`web.parallelMode: contexts`), which is far
lighter than N processes; `web.parallelMode: processes` gives each its own Chrome process and
profile instead. A hung page restarts only its own context; if the shared Chrome dies, the next
session restart starts a new one for every device. `atalanta` closes the browsers at the end of
the run, on Ctrl-C too, and a second Ctrl-C or SIGTERM kills Chrome and removes its profiles. Web devices take no cross-process lease: they are
this run's own browsers, so two concurrent `atalanta run --parallel` web runs don't wait on each
other.

`--device <id>` is checked against the devices the driver lists before anything starts. If the device is not there, the run exits 3. How the value is read depends on `--parallel`:

- **Without `--parallel`:** it is the device itself, matched by exact id or name, ignoring case. A typo like `emulator-555` is caught.
- **With `--parallel`:** it is the rule the pool uses to pick devices, ignoring case. A single value matches any device whose name or id contains it (or a `*` glob). A comma list names exact ids.

The check is skipped with a warning when the device listing fails or takes over 15 s (adb or devicectl wedged). It is also skipped for a remote adb id (`host:port/serial`) when `ATALANTA_ADB_SERVERS` is not set.

In `--parallel` runs, a device that drops off mid-run gets about 10 s to come back. After that it is out of the run, and its tests move to other devices.

Leasing failures follow cargo's rules. A lease directory on NFS, or on a filesystem without lock support, runs without cross-process leases and prints a warning. Any other lease error exits 3 and says to set `ATALANTA_LEASE_DIR`. `ATALANTA_LEASES=off` turns cross-process leasing off (one device per container).

**What a lease covers.** A lease covers Atalanta processes on **one host** that use **one lease directory**. The default directory is per user (`~/.atalanta/leases`), so two users on one farm node do not see each other's leases. To share leases between users:

1. Set `ATALANTA_LEASE_DIR=/var/lib/atalanta/leases`.
2. Make the directory group-writable (`chmod 2770` and a shared group) or sticky and world-writable (`1777`, like `/tmp`).

Lock files made there are group- (or world-) readable and writable, so both users contend for one lock.

Leases do **not** span hosts. Two machines that reach one device through a shared adb server (`adb -H`, `ATALANTA_ADB_SERVERS`) each lock on their own disk and can drive it at once. Give each host its own devices in that setup.

**CI in one command.** `atalanta run tests/app.yaml --parallel 4 --provision --app build/app.apk` does the following:

- It boots the missing devices while it hashes the build. Android devices are headless, read-only instances of one AVD. iOS devices are `atalanta-<type>-<n>` simulator clones, reused most recently used first.
- It installs the build on every device at once. The install is skipped where that exact build (SHA-256 of the `.apk`, or of the `.app` bundle's files) is already installed and unchanged since.
- `app:` in the suite config does the same as `--app`.

To provision ahead of time, run `atalanta devices up --android 4 --ios 2`. `atalanta devices down` stops only what this owner started (`--owner`, `$ATALANTA_OWNER` or the CI job id), so one CI job never stops another's emulator. Nothing boots below about 35% or 3 GB free memory, or 3 GB free disk.

## Speed

- **Settle:** after an action, the screen counts as settled once it has been unchanged for 150 ms (sampled every 25 ms; an action that changes nothing is done after 300 ms; capped at 3 s with a warning). Targets are checked before acting: enabled, and not moving.
- **iOS:** trimmed `/source` reads (556 → 58 ms), WDA's own idle waits off, W3C taps, one tree read per step, one WDA per simulator, and with `ATALANTA_KEEP_WDA=1` the next run reattaches to a running WDA and its session (the iOS Settings smoke suite: 19 s → 8–9 s wall on an iOS 26 simulator, 2026-10-25).
- **Android:** on-device tree server (~6 ms dumps), launches with `am start` on the resolved activity, and system animations off for the run, restored on the device even if Atalanta is killed (`ATALANTA_KEEP_ANIMATIONS=1` to opt out).
- `atalanta run … --profile trace.json` writes a Chrome trace (tests → steps → settles) for https://ui.perfetto.dev.
- **Android input through the tree server:** taps, swipes, keys and text are injected over the server's UiAutomation connection (any Unicode in `inputText`; no `adb shell input` process per action), screenshots come from it too, and taps check the on-screen windows first: a target under the keyboard is tapped where it's visible, or the step says what covers it.
- **iOS runner choice:** `ATALANTA_IOS_RUNNER=atalanta` uses Atalanta's own XCUITest runner (`probes/ios/AtalantaRunner`, a cold build took 25 s against WDA's 47 s on Xcode 26.0.1, and ran the Settings smoke suite in the same time) instead of WebDriverAgent.
- **Warm daemon:** `atalanta daemon start` keeps drivers and device sessions up between runs; `atalanta run … --daemon` uses it.

## App state, batching and caching

```yaml
config:
  batch: true                      # a plain launchApp after a passing test of the app is skipped
tests:
  - name: "Log in once"
    steps:
      - launchApp: { clearState: true }
      - runFlow: login
      - saveState: "logged-in"     # iOS simulator: APFS clone of the data container; Android: run-as tar (debuggable builds) or an emulator snapshot
  - name: "Redeem a voucher"
    dependsOn: ["Log in once"]     # same device, after the save; never cached
    steps:
      - restoreState: "logged-in"
      - launchApp: {}
      - tap: { text: "Vouchers" }
  - name: "Place an order"
    sideEffects: true              # never served from the result cache
    steps:
      - launchApp: {}
```

A saved state lives on the device that saved it, so a test that restores it should `dependsOn` the test that saves it: that keeps the two on one device and in order under `--parallel` and `--shuffle`, and keeps both out of the result cache.

`--cache-results` skips a test that already passed with the same app build, steps, config and device. It is for hermetic UI tests, so some tests always run:

- tests with an `exec`, `http` or natural-language step, which depend on more than the build;
- screenshot tests, `sideEffects: true` tests and `dependsOn` chains.

In CI the cache is per branch (`ATALANTA_CACHE_SCOPE` overrides it), and a pass is reused for 30 days (`ATALANTA_CACHE_MAX_AGE`).

Cache keys are salted, because steps hold interpolated values such as PINs. Outside CI the salt is made once per machine (`~/.atalanta/cache-salt`). In CI (`CI` set) there is no salt by default, so a cache file restored between runs still hits; set `ATALANTA_CACHE_SALT` from a CI secret to salt the keys there too.

## Natural-language test steps

Steps written in plain English that a model resolves to actions at run time, following the [passmark](https://github.com/bug0inc/passmark) model. They need a model API key on the first run and none on cached replays. Suites without them need no key.

```yaml
appId: "https://demo.vercel.store"
config:
  platform: web
tests:
  - name: Add product to cart
    steps:
      - "Click the Acme Circles T-Shirt"
      - do: "Select the color"
        data: { value: "White" }
      - do: "Add to cart"
        waitUntil: "the cart drawer is visible"
      - assert: "the cart shows the Acme Circles T-Shirt"
```

- **Bare strings** and `do:` are natural-language actions; `assert:` / `expect:` are checks.
- **`data`** supplies a value, and it is always the value used, whatever the model
  writes. **`waitUntil`** names a follow-up condition, and the step fails if that
  condition doesn't appear.
- **The model picks, Atalanta decides.** The planner sees a numbered list of the
  on-screen elements and answers with an operation and an element number. Atalanta
  builds the selector itself (stable id, then accessibility label, then exact text,
  indexed only when needed) and rejects answers that don't fit the screen. If the
  target isn't there, the step fails; the model doesn't guess.
- **Caching:** each step is planned once and cached to `.atalanta/nl-cache.json`, per platform. Reruns replay with no model call and no screen capture.
- **Re-planning:** if a cached action stops working because its element is gone, it is re-planned against the current screen and retried in the same run. The re-plan is reported. Two cases are not re-planned within the step, and both fail it:
  - A cached action that ran and changed nothing, though it changed the screen when it was planned. A second action after the first one acted could do anything.
  - A failed `assert:`. Re-planning a check on the current screen could pass it on another element.

  Both cases drop their cache entry, so the next attempt (a retry or the next run) plans the step afresh.
- **Values come from the test.** A typed value, an expected text, a URL or a scroll
  target must be the step's `data` or be quoted in the step; text on the screen never
  becomes one. A `goto` must be an `http`/`https` URL on the current page's origin
  (`nl.allowCrossOrigin: true` lifts the origin rule), and a key press is one of
  enter, back or home.
- **Mixing:** natural-language steps can sit beside explicit selector steps. Use whichever is clearer per step.

```bash
export ANTHROPIC_API_KEY=sk-ant-...      # or OPENAI_API_KEY, GEMINI_API_KEY, GROQ_API_KEY, …
atalanta run tests/fixtures/natural-web.yaml --platform web
```

Any of the 19 provider presets works: Anthropic, OpenAI, Azure OpenAI, Gemini, Bedrock, Vertex, OpenRouter, Groq, Mistral, DeepSeek, xAI, Together, Fireworks, Qwen, Ollama, LM Studio, vLLM or any OpenAI-compatible endpoint. Pick one with `ATALANTA_NL_MODEL=provider:model` or `config.ai`, and set only its key's variable ([docs/AI-PROVIDERS.md](AI-PROVIDERS.md)).

```yaml
config:
  nl:
    allowCrossOrigin: false   # a natural-language goto may leave the page's origin
    dataPolicy: verbatim      # describe: the model sees "<value, 5 chars>", never the value
```

Secret data (a registered secret, or a variable named like `*_PASSWORD`/`*_TOKEN`) is never sent to the model. Other `data` is sent as written, because steps like "select the colour" with `data: White` need the model to see it. With `nl.dataPolicy: describe`, every value is described instead (`<value, 5 chars>`) and masked as `<value>` in the screen list, at some cost in accuracy; the action still uses the real value.

Set `ATALANTA_NL_MODEL` to override the planner model (default `claude-haiku-5-5` on
Anthropic, a small model on every provider; provisional until measured with
`atalanta nl-eval --model … --recommend`) and `ATALANTA_NL_EFFORT` to override its effort
(default `low`). A plan is cached only after the run verified it, and test data is never part
of the cache key.

`verify: final|checkpoints|strict` (or `--verify`) adds an AI check that the test's
`description` holds on the final screen (and at `assert:`/`checkpoint:` steps). It is `off` by
default, so CI replays make no model calls. A verdict that cites no element on the screen is
"unknown", never a pass ([docs/DSL.md](DSL.md#ai-verification-verify)).
Natural-language steps work on every platform (web, iOS, Android).

## Selectors

Selector syntax is in [DSL.md](DSL.md#selectors).

```yaml
- tap: { text: "Pay", className: "Button" }          # every field must match
- tap: { text: "Edit", below: { text: "Shipping" } } # also above, leftOf, rightOf
- tap: { text: "Add", childOf: { className: "Cell", containsChild: { text: "Coffee" } } }
- tap: { text: "Add", index: 1 }                     # 2nd match in reading order
- assertVisible: { textMatches: "Order #\\d+" }      # regex, Maestro's text: semantics
- tap: { idMatches: "row_.*", index: 0 }             # regex on the id
```

How selectors match:

- **`text:`** matches exactly, then ignoring case. Whitespace and newlines are normalised, so `text: "Sign in"` finds a label drawn as `Sign\nin`. `textContains:` always ignores case.
- **`id:`** matches the whole id or its short form (`login` for `com.app:id/login`).
- **`textMatches` / `idMatches`** take a regular expression that must match the whole value, ignoring case, as in Maestro. An invalid pattern is a validation error.
- **Merged labels** (React Native's `"Points, 120, View rewards"`) match by one part only for actions, as a last resort. `assertVisible` on a part fails and names the full label.
- **Several matches:** the step acts on the first in tree order and warns, with a ready-made selector for each match (`{ text: "Add", childOf: { id: "row_tea" } }`). `settings: { selectors: { strict: true } }` makes it fail instead; strict becomes the default in 1.0.

On the web, `accessibilityId:` is the element's accessible name, as a screen reader announces it: `aria-label`, else the name from `aria-labelledby`, a `<label>`, `alt`, the text or `title`.

### Roles, accessible names and states

```yaml
- tap: { role: button, name: "Pay" }                 # Playwright's getByRole("button", { name: "Pay" })
- tap: { role: link, text: "Pay" }                   # a role with any other field
- assertVisible: { text: "Remember me", checked: true }
- tap: { text: "Next", enabled: true }               # waits until the Next button is enabled
- assertVisible: { role: tab, name: "Home", selected: true }
- assertVisible: { role: textbox, focused: true }
```

- **`role:`** takes Playwright's role names. On the web the role is computed as Playwright does (an explicit `role=`, else the tag's implicit role). On devices only unambiguous element types get a role (table below), so a plain text view or layout never matches `role:`.
- **`name:`** is the accessible name, compared like `text:`: the label, else a field's placeholder, else the text inside a button, link or tab. Unlike Playwright's default, it must match the whole name.
- **States** (`checked:`, `focused:`, `selected:`, `enabled:`) narrow another field and never find on their own. A step waits for the state, so `assertVisible: { text: "Saved", checked: true }` waits for the box to be ticked. A state the driver can't read matches neither `true` nor `false`; headless can't read `focused` or `selected`.

How device element types map to roles:

| Role | Android (class, also Compose) | iOS (`XCUIElementType…`) | Flutter (semantics) | Headless UIKit |
|---|---|---|---|---|
| `button` | `Button`, `ImageButton`, `AppCompatButton`, `AppCompatImageButton`, `MaterialButton`, `FloatingActionButton`, `ExtendedFloatingActionButton`, `ToggleButton` | `Button` | `Button` | `UIButton` |
| `link` | – | `Link` | `Link` | – |
| `checkbox` | `CheckBox`, `AppCompatCheckBox`, `MaterialCheckBox` | `CheckBox` | `Checkbox` | – |
| `switch` | `Switch`, `SwitchCompat`, `SwitchMaterial`, `MaterialSwitch` | `Switch`, `Toggle` | `Switch` | `UISwitch` |
| `radio` | `RadioButton`, `AppCompatRadioButton`, `MaterialRadioButton` | `RadioButton` | `Radio` | – |
| `radiogroup` | `RadioGroup` | `RadioGroup` | – | – |
| `textbox` | `EditText`, `AppCompatEditText`, `TextInputEditText`, `AutoCompleteTextView`, `MultiAutoCompleteTextView` | `TextField`, `SecureTextField`, `TextView` | `TextField` | `UITextField`, `UITextView` |
| `searchbox` | – | `SearchField` | – | `UISearchBar` |
| `combobox` | `Spinner`, `AppCompatSpinner` | `ComboBox` | – | – |
| `img` | `ImageView`, `AppCompatImageView` | `Image` | `Image` | `UIImageView` |
| `heading` | – | – | `Header` | – |
| `progressbar` | `ProgressBar` | `ProgressIndicator`, `ActivityIndicator` | – | `UIProgressView`, `UIActivityIndicatorView` |
| `slider` | `SeekBar`, `AppCompatSeekBar` | `Slider` | `Slider` | `UISlider` |
| `list` | `ListView`, `RecyclerView` | `Table`, `CollectionView` | – | `UITableView`, `UICollectionView` |
| `listitem` | – | `Cell` | – | `UITableViewCell`, `UICollectionViewCell` |
| `grid` | `GridView` | `Grid` | – | – |
| `tab` | `TabView` | `Tab` | – | – |
| `tablist` | `TabLayout`, `TabWidget` | `TabBar` | – | `UITabBar`, `UISegmentedControl` |
| `menu` | – | `Menu` | – | – |
| `menubar` | – | `MenuBar` | – | – |
| `menuitem` | – | `MenuItem` | – | – |
| `toolbar` | – | `Toolbar` | – | – |
| `alertdialog` | – | `Alert` | – | – |
| `dialog` | – | `Dialog` | – | – |

The inspector, MCP refs and natural-language steps offer `{ role, name }` when an element's text alone is ambiguous (a "Pay" label above a "Pay" button); MCP tool calls accept the flat form (`{"role": "button", "name": "Pay", "enabled": true}`) and `list_elements` shows each element's role and state.

**Visible** means the same on every platform: rendered, a non-empty box, and at least one pixel on screen. On the web it must also be inside the viewport and not clipped (a carousel's hidden slide), and `opacity: 0` is hidden. A covered element still counts as visible.

- `settings: { visibility: { minArea: 0.1 } }` asks for a share of the box on screen instead (Maestro uses 10%).
- Assertions don't scroll, so use `scrollUntilVisible` before asserting below the fold.

**Actionability.** Before a tap, long press or text entry, the target must be enabled and holding still (the same bounds in two reads). On the web the click must also land on the target, not on an overlay. Atalanta waits up to 2 s, then fails the step as `not actionable` and says whether the target was disabled or moving.

Some custom and React Native views report `enabled=false` but work. Add `force: true` to the step to skip the check, or set `actionability: lenient` in the config to act with a warning:

```yaml
- tap: { id: "rn_pay_button" }
  force: true
```

**Negative checks need the app in front.** `assertNotVisible` fails when another app is in front (the launcher, a browser, a share sheet), because that screen proves nothing about yours. After a step that leaves the app on purpose (`openLink`, `pressKey: home`) it runs with a note. `appInFront: false` allows it anywhere:

```yaml
- assertNotVisible: { text: "Share" }
  appInFront: false
```

## Visual checks

```yaml
- assertScreenshot: "home"
- assertScreenshot: { name: "cart", mask: [ { id: "clock" } ], clusterPx: 20 }
- assertScreenshot: { name: "card", crop: { id: "offer_card" } }          # compare only this element
- assertScreenshot: { name: "hero", crop: { x: 0, y: 120, width: 390, height: 300 } }  # or this rect
- assertScreenshot: { name: "chart", comparator: perceptual }             # or tolerance: 24
```

Once the screen holds still, it is compared with `atalanta-baselines/<platform>/<W>x<H>/<name>.png` next to the suite. Each screen size and orientation keeps its own baseline.

- **Pass/fail:** it fails on a *concentrated* change (a cluster of `clusterPx`, default 20, changed pixels, like a wrong price) even on a 99.9% identical screen, or when fewer than `threshold` of the compared pixels match. `threshold` is a **share of pixels** (0..1, default 0.98), not a colour tolerance as Playwright's `threshold` is.
- **When a pixel counts as changed:** with `comparator: strict` (default), when a channel differs by more than `tolerance` (default 16). With `comparator: perceptual`, by colour distance as pixelmatch does, which forgives shading drift between hosts. Anti-aliased edges are ignored either way.
- **Masks and crops:** the status bar is masked, and so is every match of each `mask:` selector. `crop:` (a selector or a rect) compares only that part. Masks may cover at most half of what is compared; crop instead.
- **Missing baselines:** a missing baseline is written and the step **fails** ("created; review and commit it"), so a new baseline never passes unseen. The next run compares against it.
  - `--update-baselines=missing` writes missing baselines and passes; use it when adding a device or screen size.
  - `--update-baselines` rewrites every missing or changed baseline. `ATALANTA_UPDATE_BASELINES=missing|changed` does the same.
- **Reviewing diffs:** expected, actual and diff images go to `atalanta-results/diffs/`.
  - `atalanta baselines review --serve` shows them side by side with Accept and Reject buttons.
  - `atalanta baselines accept <name|all>` makes the actual screen the baseline. Add `--baselines-dir` for artifacts downloaded from CI.
  - A baseline that changed since the failing run is skipped, so an old frame never replaces a newer baseline.
- **Frozen status bar** (Android not yet run on a device): `config: { screenshots: { freezeStatusBar: true } }` sets a fixed clock, battery and signal (Android demo mode, `simctl status_bar` on iOS simulators) and compares the bar instead of masking it. It is undone when the run ends. Where it doesn't take (a real iPhone), the bar stays masked, with a warning.

## Headless

`--driver headless` renders Android layouts and iOS XIBs/storyboards on the CPU. It is an **approximate smoke renderer**: layout, colours, text, opacity, corner radius and bold are drawn; attributes it parses but can't draw (images and drawables, elevation and shadows, transforms, custom fonts, italic) print one warning each per run. Use it to catch layout changes, not to match device pixels.

```yaml
config:
  driver: headless
  headless: { width: 1080, height: 1920, devicePixelRatio: 2.625, fontScale: 1.3 }
  flutter: { hierarchy: semantics }   # the default; `widgets` is a deprecated opt-out
```

- `devicePixelRatio`: physical px per logical px. For native headless it is the same as `density` (set one); for Flutter it sizes the test surface as `width` x `height` physical px at that ratio (unset: dpr 1).
- `fontScale`: text size multiplier for native headless renders (default 1), like the system font-size setting.
- `inputText` appends to what the field holds, as on devices; `clearText` empties it.
- Flutter headless matches the **semantics tree** by default, as the device drivers see the app (`text:` a merged label, `id:` a `Semantics(identifier:)`); `hierarchy: widgets` (or `ATALANTA_FLUTTER_HIERARCHY=widgets`) keeps the old widget tree with a deprecation warning. Flutter older than 3.19 is a configuration error in headless mode (an unknown version, such as `0.0.0-unknown` from a shallow SDK clone, skips the check) (see `crates/atalanta-flutter-bridge/README.md`).

## Flakiness, reports and healing

### Reports

- **`--report junit,json,html,github,allure`** writes several at once. `report.html` is one self-contained file; `github` (on by default in GitHub Actions) adds annotations on the failing line and a job summary.
- **Errors point at the suite:** `tests/app.yaml:42: tap { text: "Pay" }: Element not found …`. JUnit cases carry `file` and `line` too.
- **Traces:** a failed test keeps its trace in `atalanta-results/traces/<test>/`: each step's selector, matched element, timing and the screens it read. In `report.html`, clicking a step shows its screen with the element boxed. `--trace always` keeps passing tests' traces too.
- **Secrets** are masked in every report and log, line by line for multi-line values such as PEM keys.
- **`--junit-classname suite`** groups JUnit cases by suite file (default: one `atalanta` class). Changing it resets CI test history once.
- **Exit codes:** 0 passed, 1 a test failed, 2 config or usage, 3 device, 4 suite timeout, 5 internal ([CLI.md](CLI.md#exit-codes)). Ctrl-C and SIGTERM still write the reports, from the tests that finished.

### Flaky tests

- **Retries** (`--retries N`) mark a test that passed only on retry as flaky. `--fail-on-flaky` (or `retry: { flakyResult: fail }`) makes that exit 1.
- **History** flags a test as flaky when it flips or needs a retry in 15% or more of 5+ runs, and clears it after 10 straight passes. It is kept per device model and OS, so the report can say `flaky only on iPhone SE / iOS 17`. Runs where most tests fail are treated as outages and not recorded.
- **History in CI:** each job uploads its `atalanta-history.json`; `--history-from 'history/*'` merges them into the next run ([CI.md](CI.md)).
- **Quarantine:** `atalanta-quarantine.yaml` next to the suite forgives known failures (test plus error signature), only when every failure in the run is a known one. Entries can `expires: 2026-12-31` or be `flaky-only: true`.
- **`--detect-new-flakes`** reruns tests new to the history up to 10 times after they pass. `--flaky-confidence 0.99` (with `--parallel`) runs enough copies of a known-flaky test on different devices to pass it with that confidence.

### Self-healing

<p><img src="../assets/self-healing.webp" width="1600" height="901" alt="A login button's id changed since the last passing run; Atalanta scores the elements on screen against saved snapshots, uses the best one only if it scores at least 0.8 and is clearly ahead, passes locally with a warning, and in CI fails the step with the fix to accept with atalanta heal --accept"></p>

When a selector stops matching, Atalanta compares the screen with snapshots of that element from earlier passing runs, and uses a match only when it is clear-cut.

- **Modes** (`healing.mode`): `auto` (the default locally) uses the match and passes; `report` (the default in CI) fails the step and prints the fix; `off`. A healed test shows as `PASSED (healed n)` in every report.
- **Reviewing heals:** `atalanta heal -c suite.yaml` lists the queued heals in your own selector form. `--accept` writes them into the suite, `--discard` drops them, and `--reject <N>` drops one for good, so it is never proposed again for that app.
- **CI** is detected from `CI`, `GITHUB_ACTIONS`, `GITLAB_CI`, `BUILDKITE` and similar variables; `false`, `0` or empty doesn't count.

### Lint and memory

- `atalanta lint` flags fixed `wait:` steps and another tool's selector syntax (Playwright's `>>` and `text=`, jQuery's `:contains()`). `atalanta migrate waits suite.yaml --write` removes waits before a step that already waits for its element.
- **Memory check** (Android; not yet run on a device): with `config: { performance: { enabled: true } }`, a test fails when the app's peak memory (PSS) rises more than `pssGrowthThresholdPct` (default 15) above its saved baseline. Only a clean pass updates the baseline.

## Migrate from Maestro

```bash
atalanta migrate maestro ./maestro-flows/ --dry-run   # what would not convert; nothing written
atalanta migrate maestro ./maestro-flows/
```

The dry run ranks the Maestro commands that don't convert cleanly by how many flows they affect (`--report-json` for JSON), so you know the work before you switch.

- **Converts as is:** most steps, `optional: true`, `openLink`, and Maestro's `enabled`/`checked` state filters. `killApp` becomes `stopApp`; a counted `repeat` is unrolled.
- **Converts with a change:**
  - `runFlow when: { visible: … }` becomes an optional block that checks the condition first.
  - `assertWithAI` becomes a natural-language `assert:` (needs a model key).
  - `setLocation`, `setPermissions`, `addMedia` and similar become `exec` steps running `adb` or `xcrun`, which are added to `config.exec.allow`.
  - A flow's `env:` becomes defaults (`${NAME:-value}`); variables from a `.env` file come from `atalanta run --env-file .env`.
- **Needs rewriting by hand:** JavaScript (`runScript`, `evalScript`, `${…}` expressions), `while:` loops and `copyTextFrom`/`pasteText`. The converter suggests the replacement: usually an [`http` step](DSL.md#http-and-api-tests) or `exec` step with `capture:`.

## Command cheat sheet

The commands you reach for most, grouped by task. Every flag is in [CLI.md](CLI.md). In the examples, `suite.yaml` is a suite file or a folder of them.

### Set up

Check the machine, then write a first test from the app on screen.

```bash
atalanta doctor              # adb, Xcode, devices, Chrome, AI keys; --fix applies the safe fixes
atalanta init --run          # a first test from the running app, plus a CI example
atalanta validate suite.yaml # check a suite without running it
```

### Run tests

```bash
atalanta run suite.yaml
atalanta run suite.yaml --parallel 4 --retries 1 --report junit,html
```

| Flag | What it does |
|---|---|
| **Where** | |
| `--device`, `-d <id>` | Run on this device. Default: the first free booted one |
| `--parallel N` | Spread tests over up to N booted devices |
| `--provision` | Boot what `--parallel` is missing first |
| `--app <path>` | Install this build first (skipped if it's already there) |
| `--daemon` | Run through `atalanta daemon`, with drivers kept warm |
| **What** | |
| `--tags`, `--filter` | Only matching tests |
| `--changed-since <ref>` | Only tests a change can affect. Add `--fail-if-none` to exit 2 when none are |
| `--failed-first`, `--last-failed` | Reorder by, or limit to, recent failures |
| `--cache-results` | Skip tests that passed with nothing changed |
| **CI** | |
| `--shard M/N` | Run shard M of N (1-based) |
| `--shard-timings <file>` | Balance shards by past durations (history JSON or JUnit XML) |
| `--history-from <glob>` | Merge the history other CI jobs uploaded |
| **Results** | |
| `--report <list>` | `junit` (default), `json`, `html`, `github`, `allure` |
| `--retries N` | Retry failures. A pass on retry is reported as flaky |
| `--fail-on-flaky` | Make a flaky pass exit 1 |
| `--trace always` | Keep every test's trace, not just failed ones |
| **Overrides** | |
| `--set key=value` | Override a setting or config key for this run (repeatable) |
| `--update-baselines[=missing]` | Rewrite screenshot baselines, or only write missing ones |

[All run flags](CLI.md#run-flags)

### Find flaky and slow tests

```bash
atalanta run suite.yaml --hunt 5          # 5 perturbed rounds; reports tests that flip and why
atalanta run suite.yaml --shuffle         # random order, to expose order-dependent tests
atalanta run suite.yaml --profile-steps   # where the time went, per action
atalanta history flaky --max-rate 0.1     # flake rate per test from recorded runs
```

### Debug a failure

```bash
atalanta trace view                       # open the failed test's trace.html
atalanta inspect --open                   # live device mirror, selector picker, run and explore panels
atalanta repl -d <device>                 # run steps one at a time
atalanta run suite.yaml --pause-on-failure
```

### Maintain suites

```bash
atalanta lint -c suite.yaml               # fragile selectors and fixed waits
atalanta heal -c suite.yaml --accept      # write healed selectors into the suite
atalanta baselines review --serve         # failed screenshot checks, side by side
atalanta baselines accept <name|all>      # make the new screen the baseline
atalanta migrate maestro ./flows/         # convert Maestro flows
```

### Devices

```bash
atalanta devices up --android 2 --ios 1   # boot emulators and simulators for a parallel run
atalanta devices down                     # stop what `up` started
atalanta device list
atalanta daemon start                     # keep drivers warm between runs
```

### AI and agents

```bash
atalanta explore "<goal>" --app-id <app-id>   # an agent writes a test that replays with no model
atalanta gate test.yaml --goal "<goal>"       # check a hand-written or exported test can be trusted
atalanta mcp install                          # register the MCP server with your coding agents
```

See [Explore](EXPLORE.md) and [From a coding agent](AGENTS.md).

### Global options

These work with any command.

| Option | What it does |
|---|---|
| `--color auto\|always\|never` | Colour output. `NO_COLOR`, `CLICOLOR` and `CLICOLOR_FORCE` are honoured |
| `atalanta settings [filter]` | Every named setting with its default and allowed values |
| `atalanta schema -o atalanta.schema.json` | JSON Schema for editor completion |

Exit codes are the same for every command: 0 passed, 1 a test failed, 2 config or usage, 3 device, 4 suite timeout, 5 internal ([details](CLI.md#exit-codes)).

## Configuration

[DSL-REFERENCE.md](DSL-REFERENCE.md) is the complete schema.

```yaml
appId: com.example.app
config:
  platform: android          # ios | android | web
  app:                       # installed before the first test, by hash (or one path for both)
    android: build/app.apk
    ios: build/App.app
  sync:
    quietMs: 150             # settled after this long unchanged
    reactionMs: 300          # an action that changes nothing is done after this
    settleCapMs: 3000        # then warn and continue
    timeoutMs: 10000         # element waits
    maxTimerMs: 1500         # in-app probe: one-shot timers / delayed work due later than this don't count
  retry:
    count: 1
  actionability: strict      # strict (default) | lenient: act on a disabled or moving target with a warning
  healing:
    mode: report             # auto (default locally) | report (default in CI: fail with the patch) | off
  artifacts:
    on_failure: true
    output_dir: ./atalanta-results
    screenshots: onFailure   # screenshot: steps — always | onFailure (written only if the test fails) | never
    stepScreenshots: true    # the screen after every step, written only for a failing test
  settings:                  # named driver settings (`atalanta settings`); `--set` overrides
    android: { scroll: semantic }
    ios: { text: auto }      # auto | paste | keys
  web:                       # platform: web
    device: "Pixel 7"        # optional mobile-web profile (see below)
    settle: { reactionMs: 30, capMs: 1000 }   # web-only settle timings; win over sync.* here
    mocks:
      - { url: "*/api/users", json: [{ name: "Ada" }] }
    block: ["*google-analytics*"]
tests:
  - name: "Log in"
    steps:
      - launchApp: { clearState: true }
      - tap: { text: "Log in" }
        timeoutMs: 5000
      - tap: { id: "counter" }
        settle: none         # act and move on (or { quietMs: 50, capMs: 500 } for this step)
      - tap: { text: "Not now" }
        optional: true       # a failure is a warning in the report; the test goes on
      # `runFlow: x` with `optional: true` stops the flow at its first failing step (one
      # warning), skips the rest of that flow and goes on after it (Maestro's optional subflow)
      - setConfig: { sync.timeoutMs: 20000, android.text: fast }   # rest of this test only
      - inputText: { selector: { id: "user" }, text: "${TEST_USER:-ada}" }   # ${VAR}, ${VAR:-default}, ${VAR:?error}; $${ is a literal ${, $$${PRICE} is $ then the value
      # web only (validate refuses it on android/ios); dropped at test end:
      # - mockRequest: { url: "/api/save", method: POST, status: 500, json: { error: down } }
```

For editor completion, run `atalanta schema -o atalanta.schema.json` and put `# yaml-language-server: $schema=./atalanta.schema.json` on a suite's first line.

### Platform notes

The behaviour that differs by platform. How each driver works is in [DRIVERS.md](DRIVERS.md).

**Keys.** `pressKey` takes `back`, `home`, `enter`, `volumeUp`, `volumeDown`, `backspace`, `tab`, `escape`, `delete` and the four arrows.

- `back` is always navigation (Android's back button, iOS's back button, browser history), never "delete a character". Use `backspace` for that.
- A key the platform can't send is a config error at validation, not a silent pass. iOS has no `escape`, `delete` or arrows; a browser has no volume keys; headless has no keyboard.

**Typing.** `inputText` fails when its tap left the focus somewhere else, so text never lands in the previous field.

- A field that moves as it takes focus (a search bar sliding up, a form scrolling above the keyboard) still passes.
- Focus inside a cross-origin payment frame (Stripe, Adyen) can't always be read; typing is allowed when the tap landed in that frame.
- To turn the check off: `web.focusCheck: off`, `android.focusCheck: 0` or `ATALANTA_IOS_FOCUS_CHECK=off`.

**Element state.** Drivers report `focused`, `selected`, `checked`, `obscured` (a password field) and `visible_bounds` where they can. Headless can't tell `focused` or `selected`, so those are left out there.

**Web.**

- **Settle:** after an action, Atalanta waits for the DOM and finite animations to stop, then for network idle. Tune it with `web.settle: { reactionMs, quietMs, capMs }`; `sync.mode: none` skips it. Long-lived websockets, event streams and polls don't count, and `web.networkIgnore` adds more URLs to ignore.
- **Mocks:** `mockRequest` takes `url` (a glob, else a substring), `method`, `status`, one of `json`/`body`/`file`, `headers`, `delayMs`, `block` and `times`. `clearMocks` drops them.
- **`<select>`:** `inputText` picks the option whose value, else visible label, matches the text. A missing option fails with the list of options.
- **Swipes:** `swipe: up` is the finger moving up, so the page scrolls down, as on a phone.
- **Mobile web:** `web.device: "Pixel 9 Pro XL"` (any name from Playwright's device list, optionally with ` landscape`) sets the viewport, pixel ratio, user agent and touch. It is Chromium's responsive mode, not Safari.
- **Cross-origin iframes** (card fields, OAuth buttons, embedded checkouts) are searched when the page itself has no match, and taps, typing and assertions work inside them. Layout relations like `below:` and mocks don't reach into them. `web.frames: 0` turns this off.
- **Parallel contexts** share one Chrome process by default, so a browser crash takes every web device in the run down with it. `web.parallelMode: processes` isolates them.

**Android.** `id:` also matches a Compose `testTag` (`android.composeTestTag: 0` turns it off).

**iOS.**

- A tap guard keeps taps off the keyboard and status bar. `ATALANTA_IOS_TAP_GUARD=off` turns it off; `ios.tapGuardStatusBar: 0` drops only the status-bar rule, for apps that hide the bar.
- `ios.verifyTap: true` (AtalantaRunner only) checks what is drawn at each tap point first and fails a tap that would hit an overlay. It costs one snapshot per tap.

**React Native.** `framework: react_native` runs on a device or simulator like a native app. `testID` is the Android resource-id and the iOS accessibility identifier, so `id:` works. With the [in-app sync probe](DRIVERS.md#in-app-sync-probes), steps also wait for JS timers, `fetch` calls, native animations and Fabric mounts. There is no headless React Native.

**In-app sync probe.** When polling the screen isn't enough, the probe tells Atalanta when the app is idle: one-shot timers due within `sync.maxTimerMs`, the app's requests (on Android, through `AtalantaOkHttpInterceptor`) and animations. Pollers and looping animations stop counting after a while, so they never keep a step waiting forever. Setup is in [DRIVERS.md](DRIVERS.md#in-app-sync-probes).

### Other environment variables

Most settings are in the table `atalanta settings` prints (each with its `ATALANTA_*` variable; [DSL-REFERENCE.md](DSL-REFERENCE.md)). These are read directly:

| Variable | Default | What it does |
|---|---|---|
| `ATALANTA_ADB_SERVERS` | unset | Remote adb servers, `host:port,…`; their devices are named `host:port/serial` |
| `ATALANTA_WDA_URL` | unset | Use a WebDriverAgent you run yourself |
| `ATALANTA_AVD`, `ATALANTA_DEVICE_TYPE`, `ATALANTA_EMULATOR_PORT` | unset | What `run --provision` boots |
| `ATALANTA_MIN_FREE_MEMORY_PCT`, `ATALANTA_MIN_FREE_MEMORY_GB`, `ATALANTA_MIN_FREE_DISK_GB` | `35`, `3`, `3` | Provisioning stops below these |
| `ATALANTA_ADB_HOST`, `ATALANTA_ADB_PORT` | `127.0.0.1`, `5037` | The adb server Atalanta talks to |
| `ATALANTA_EMULATOR_PATH` | the SDK's `emulator`, else `emulator` on `PATH` | The emulator binary `atalanta devices up` starts |
| `ATALANTA_EMULATOR_COLD_BOOT` | off | `1` cold-boots emulators instead of loading the AVD's snapshot (the snapshot is never saved over either way) |
| `ATALANTA_XCRUN_PATH` | `xcrun` | The `xcrun` used for `simctl` and `devicectl` |
| `ATALANTA_IOS_STOP_TIMEOUT_MS` | `10000` | How long stopping the iOS runner app may take |
| `ATALANTA_USBMUX_TIMEOUT_MS` | `5000` | Deadline of each request to usbmuxd (the USB forward to a cabled iPhone) |
| `ATALANTA_SCREENSHOT_STABLE_MS` | `5000` | How long `assertScreenshot` waits for the screen to hold still when the step sets no `timeoutMs` |
| `ATALANTA_WEB_FLUTTER_SEMANTICS` | on | `off` stops Atalanta turning on a Flutter web app's semantics tree |
| `ATALANTA_WEB_SW` | service workers bypassed | `allow` keeps a page's service worker in the request path (mocks may then be bypassed) |
| `ATALANTA_FLUTTER_HIT_VISIBILITY` | off | `1`: in the headless Flutter bridge, `assertVisible` also needs a tap at the element's centre to reach it, so a widget under an overlay is not visible (the bridge config's `hitTestVisibility` wins) |
| `ATALANTA_STATE_DIR` | `~/.atalanta/state` | Where `saveState` keeps app state |
| `ATALANTA_INSTALLS_DIR` | `~/.atalanta/installs` | Where the markers of hash-checked app installs live |
| `ATALANTA_DAEMON_SOCKET` | `~/.atalanta/daemon.sock` | The socket of `atalanta daemon` |
| `ATALANTA_EXPLORE_SHOTS_DIR` | unset | `atalanta explore` writes each screenshot the model saw there as `turn-NN.png` (for an outside judge, such as a benchmark harness) |

## Troubleshooting

`atalanta doctor` is the first step for anything about the machine or a device: it names each fix as a command, and `--fix` applies the safe ones.

| Symptom | Cause | What to do |
|---|---|---|
| `Failed to execute adb` | adb is not installed or not on `PATH`. | Run `atalanta doctor -p android`. It says where the SDK is and prints the `export PATH=…` line. `ATALANTA_ADB_PATH` points at another adb. |
| `ADB connection lost`, or `Circuit breaker is open for device …` | The driver stopped answering, so Atalanta stopped sending it commands. | Run `atalanta doctor --fix`, which restarts a wedged adb server and reconnects offline devices. Then run again. |
| `WDA … failed to build with Xcode …` | Usually not the WebDriverAgent tag. Likely causes are an unaccepted Xcode licence, `xcode-select` pointing at the command line tools only, or no simulator runtime. | Run `atalanta doctor -p ios`. It checks all three and prints the fix. |
| `Failed to clone WebDriverAgent` | The CI runner cannot reach GitHub. | Point `ATALANTA_WDA_URL` at a WebDriverAgent you run yourself, or let the runner reach github.com once so the build is cached. |
| The first iOS run sits for a minute in `xcodebuild` | Atalanta builds WebDriverAgent on the first iOS run, once per Xcode version. | Wait. Later runs reuse the build. |
| `Element not found: … after …ms` | The selector matches nothing on the screen at that moment. | Run `atalanta trace view atalanta-results` to see the screen at the failure with the nearest elements. `atalanta inspect --open` lets you hover the element and copy its selector. |
| `Element … is not actionable: …` | The target never held still, stayed disabled or was covered. | Wait for it first (`assertVisible`), or put `force: true` on the step to act anyway. `config.actionability: lenient` makes the whole suite act with a warning. |
| `Sync timeout: UI did not stabilize …` | The screen kept changing: a spinner, an animation, a ticking clock. | Put `settle: none` on that step, or raise `config.sync.settleCapMs`. |
| `Missing required environment variable(s): X` | The suite uses `${X}` and nothing sets it. | Pass `--env X=value` or `--env-file .env`, or export it in the shell. |
| A test passes locally and fails in CI on the first step | The device is not booted yet, or another job holds it. | Run `atalanta devices up --android 1` in the job. Exit code 3 is a device problem; retry it (see [CI.md](CI.md)). |
| `atalantahq/atalanta@v0.2.0` not found in a workflow that `atalanta init --ci github` wrote | Atalanta 0.2.0 has not been released, so the Action tag does not exist. | Until it does, build from a checkout ([README](../README.md#install)). |

## Platform requirements

What each platform needs on the host. [DRIVERS.md](DRIVERS.md) covers how each driver works.

### iOS

- macOS with Xcode installed
- Xcode Command Line Tools
- WebDriverAgent (auto-bootstrapped on first run: a pinned tag, built once per Xcode: v16.14.1 where the simulator platform ships `lib_TestingInterop.dylib`, v16.12.10 otherwise; a clone of a pinned tag must check out the commit Atalanta pins for it, or the bootstrap stops; a cached clone at another commit is cloned again, and a cached build is reused only when it records the pinned commit. `ATALANTA_WDA_REF` picks another tag, unchecked)
- **Real iPhones/iPads** (connected by USB, Developer Mode on): set `ATALANTA_IOS_TEAM_ID` to your Apple team so WebDriverAgent can be signed (`ATALANTA_WDA_BUNDLE_ID` overrides the runner's bundle id). Atalanta forwards WDA's port over usbmuxd and uses `devicectl` to install and launch. `clearState` can't wipe app data on a device; use `reset: { strategy: reinstall, appPath }`.
- **Wi-Fi-only iPhones** fail with "connect a cable", because the runner would listen on the phone's Wi-Fi address. To allow it anyway, set `ios.allowWifiRunner: true` with `ios.runner: atalanta`, whose requests always need a per-launch token (`ios.runnerToken` sets a fixed one).
- **App crashes on a device:** Atalanta copies the device's crash reports to `atalanta-results/crashlogs/<test>/` and names the crash in the failure. Later steps in that test fail at once with the crash instead of waiting out their timeouts. Not yet verified on a device.

### Android

- Android SDK with platform-tools
- `adb` available in PATH
- An emulator or connected device

## Glossary

Terms these docs use.

| Term | Meaning |
|---|---|
| **suite** | One YAML file: an `appId`, optional `config`, reusable `flows`, and `tests` ([DSL.md](DSL.md#a-suite)). `atalanta run`, `validate` and `-c` all take a suite file. |
| **test** | One entry under `tests:`, a named list of steps. Maestro calls a test file a *flow*; Atalanta does not. |
| **flow** | A reusable group of steps under `flows:`, inlined by `runFlow: <id>` ([DSL.md](DSL.md#flows)). |
| **step** | One action or assertion in a test, such as `tap`, `inputText` or `assertVisible`. |
| **selector** | How a step names an element: `id`, `text`, `accessibilityId`, a role, and on the web `css:`/`xpath:` ([DSL.md](DSL.md#selectors)). |
| **ref** | A short handle like `@e12` that `atalanta snapshot` or MCP `observe` gives each element on screen. An agent acts by ref; a ref from an older screen fails with `STALE_REF` instead of hitting something else. |
| **settle** | After an action, Atalanta waits until the screen stops changing (unchanged for 150 ms, capped at 3 s with a warning) before the next step. This is why suites need no `sleep`. Details under [Speed](#speed). |
| **actionable** | A target that is enabled and holding still (two reads agree on its bounds). Atalanta checks this before a tap or text entry. |
| **lease** | A per-device lock (a file lock under `~/.atalanta/leases`) so two Atalanta processes on one host, such as a run, the console and an agent, never drive one device at once. |
| **grounding** | The rule that model output never becomes a selector directly: the model names an element by its number on the screen list, and code builds and checks the selector. Typed text follows the same rule unless you opt in otherwise ([EXPLORE.md](EXPLORE.md)). |
| **trust gates** | The checks a test written by `atalanta explore` passes before it is called *trusted*: it replays 5 times with no model, it fails when its last tap is moved to a neighbouring element, and one assertion names a word of the goal ([EXPLORE.md](EXPLORE.md#trust-gates)). |
| **healing** | When a selector finds nothing, Atalanta scores the elements on screen against snapshots of that element from earlier passing runs, and uses a match only when it is clear-cut. In CI it reports the fix instead of passing ([Flakiness, reports and healing](#flakiness-reports-and-healing)). |
| **baseline** | The saved reference image an `assertScreenshot` step compares against, under `atalanta-baselines/` next to the suite. `atalanta baselines` reviews and accepts new ones. |
