# Atalanta

Atalanta runs test suites on Android emulators, iOS simulators and Chrome from one static binary, with API steps in the same file. Write the tests in YAML, or let an agent drive your app and write them. A saved test replays in CI without calling a model.

<p><img src="../assets/hero.gif" width="1280" height="800" alt="A four-step YAML test opens Settings, General and About on an iOS 26 simulator and checks that the iOS version is shown; the terminal reports 1 passed in 8.2 seconds"></p>

<div class="paths">
<a class="path" href="../docs/DSL.md"><strong>Write your first suite</strong><span>The YAML format, selectors and API steps.</span></a>
<a class="path" href="../docs/EXPLORE.md"><strong>Let an agent explore your app</strong><span>It reaches a goal once and saves a test that replays with no model.</span></a>
<a class="path" href="../docs/AGENTS.md"><strong>Connect Claude Code or Cursor</strong><span>The MCP server, or plain shell commands.</span></a>
</div>

## Install

```bash
brew install atalantahq/tap/atalanta
# or, on macOS / Linux:
curl -fsSL https://raw.githubusercontent.com/atalantahq/atalanta/main/install.sh | sh
```

From a checkout: `cargo install --path atalanta-cli --locked`. The npm and crates.io packages are not published yet.

## Quick start

Start an emulator or simulator with your app installed, then:

```bash
atalanta doctor          # checks adb, Xcode, devices, Chrome and AI keys; --fix applies the safe fixes
atalanta init --run      # writes a first test from the app's launch screen and runs it
atalanta explore "open Network & internet" --app-id com.android.settings   # an agent writes a test
atalanta run open-network-internet.yaml                                    # replays it, no model
```

In CI:

```bash
atalanta run tests/ --parallel 4 --report junit,github --retries 1
```

The first iOS run builds WebDriverAgent, which takes about a minute once per Xcode version. Sharding and the GitHub Actions example are in [CI](../docs/CI.md).

## Platforms

| Platform | Driven with | Requires |
|---|---|---|
| Android | adb and Atalanta's on-device UI server | Android SDK platform-tools |
| iOS | WebDriverAgent or Atalanta's own XCUITest runner | macOS with Xcode |
| Web | Chrome DevTools Protocol | Chrome or Chromium |
| API | HTTP | Nothing: runs on macOS and Linux with no device |

Windows is not supported. WSL2 works as Linux. Details per platform are in [Drivers](../docs/DRIVERS.md); what has been run on which devices is in [Verification status](../docs/STATUS.md).

## Example

```yaml
appId: com.example.app
tests:
  - name: Log in and open an order
    steps:
      - launchApp: { clearState: true }
      - inputText: { selector: { id: email }, text: "qa@example.com" }
      - inputText: { selector: { id: password }, text: "${LOGIN_PASSWORD}" }
      - tap: { id: login_button }
      - assertVisible: { text: "Welcome" }
      - do: "open the first order"          # natural language, cached once verified
      - http:
          method: GET
          url: https://api.example.com/orders/latest
          expect: { status: 200 }
          capture: { ORDER_ID: id }
      - assertVisible: { text: "${ORDER_ID}" }
```

Secrets are typed by name (`${LOGIN_PASSWORD}`) and masked in every report, log and trace.

## When a test fails

Each failed test gets a video, the device and app logs, and one `trace.html`: the steps with their timings, the screen at the failing step, the selector and the closest elements that were on screen. Nothing is uploaded.

<p><img src="../assets/trace.png" width="1440" height="900" alt="trace.html for a failed iOS test: four steps on the left, the last one red; the recorded video and the screenshot of the About screen; the failing selector text=Carrier and a table of the closest elements on screen"></p>

`atalanta inspect --open` opens the local console: a live mirror of every booted device and the browser, with the selector under the cursor. See [CLI](../docs/CLI.md#inspect).

## Compared with Maestro and Appium

| | Atalanta | Maestro | Appium |
|---|---|---|---|
| Tests are written in | YAML | YAML | Code, through a WebDriver client |
| Runs as | One static binary | A Java CLI | A Node.js server plus a driver per platform |
| API calls in a test | An `http` step, with values captured for later UI steps | JavaScript in `runScript` | An HTTP library in the test code |

Atalanta also has:

- **Web in the same format.** Chrome over the DevTools Protocol, headless by default.
- **Agent-written tests with checks.** `atalanta explore` keeps a test only after five model-free replays and a moved-tap check.
- **Local failure evidence.** Video, logs and `trace.html` on your machine, with no cloud account.

> **Coming from Maestro?** `atalanta migrate maestro ./flows/` converts your flows and lists anything it skipped.

## FAQ

### Does a saved test call an AI model?

No. A model is used to write a test with `atalanta explore` and to resolve a `do:` step before it is cached. Replays make no model calls.

### Do I need an API key?

Only for `explore` and `do:` steps. Plain YAML tests need none. Local models work too: see [AI providers](../docs/AI-PROVIDERS.md).

### What does the AGPL mean for my app?

Using the binary to test your own apps puts no obligations on those apps or their tests. Copying Atalanta's code into another project, or running a modified version as a network service, means releasing that work under the AGPL-3.0.
