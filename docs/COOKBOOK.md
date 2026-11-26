# Cookbook

Recipes for things people ask how to do, using only steps that exist today. Each one is a starting point: change the ids, URLs and file names to your app. The step arguments are in the [DSL reference](DSL-REFERENCE.md), and the prose is in [DSL.md](DSL.md).

> Status: the recipes are checked to parse and validate. None has been run against a real app on a device ([STATUS.md](STATUS.md)).

## Open a deep link

`openLink` is `goto` under Maestro's name. On a device it opens the URL as a deep link; on the web it navigates.

```yaml
appId: com.example.app
tests:
  - name: A shared order link opens the order
    steps:
      - launchApp: { clearState: true }
      - openLink: "myapp://orders/1042"
      - assertVisible: { text: "Order 1042" }
```

An https link that the app claims (a universal link or an app link) may open in the browser instead if the app is not set up to handle it on that device. Use the custom scheme when the test is about the screen and not about the link setup.

## Read a one-time code from a mail API

Point the app at a test mail server, such as [Mailpit](https://mailpit.axllent.org/), and read the message with `http`. `retry` sends the request again while its checks fail, which covers the seconds the mail takes to arrive. `capture` with `regex` takes the first group from the response body.

```yaml
appId: com.example.app
config:
  http:
    baseUrl: http://localhost:8025
tests:
  - name: Sign in with an emailed code
    steps:
      - http: { method: DELETE, url: /api/v1/messages }
      - launchApp: { clearState: true }
      - inputText: { selector: { id: email }, text: "qa@example.com" }
      - tap: { id: send_code }
      - http:
          method: GET
          url: /api/v1/message/latest
          expect: { status: 200 }
          retry: { count: 10, intervalMs: 1000 }
          capture: { OTP: { regex: "code is (\\d{6})" } }
      - inputText: { selector: { id: code }, text: "${OTP}" }
      - tap: { id: verify }
      - assertVisible: { text: "Welcome" }
```

- The mail server must be reachable from the machine running Atalanta. On an Android emulator the app reaches it at `10.0.2.2`; on an iOS simulator at `localhost`.
- `DELETE /api/v1/messages` with no body deletes every message, so an old one is never read. `GET /api/v1/message/latest` returns the newest message as JSON (`ID`, `Subject`, `From`, `To`, `Text`, `HTML`, ...) and has no message to return until one arrives; the `retry` waits until the step's checks pass.
- The regex runs over the whole JSON body, so it sees the `Text` and `HTML` fields. Match text that is the same in every mail. To pick a mail by recipient or subject, `GET /api/v1/search?query=to:qa@example.com` lists matches (`messages[].ID`, `Snippet`); fetch one with `/api/v1/message/<ID>`.
- `OTP` is a secret-looking name, so the captured code is masked in reports and traces.

## Test an app upgrade

The new build is installed over the old one with `exec`, which keeps the app's data, then the test checks that the data survived. `exec` is off unless the program is listed in `config.exec.allow`.

```yaml
appId: com.example.app
config:
  exec:
    allow: [adb]
tests:
  - name: Notes survive an upgrade
    steps:
      - launchApp: { clearState: true }
      - tap: { id: new_note }
      - inputText: { selector: { id: note_text }, text: "written on the old build" }
      - tap: { id: save }
      - stopApp: {}
      - exec:
          run: [adb, -s, "${ATALANTA_DEVICE_ID}", install, -r, build/app-new.apk]
          expect: { contains: "Success" }
        timeoutMs: 120000
      - launchApp: {}
      - assertVisible: { text: "written on the old build" }
```

Install the old build before the run, with your CI script. On iOS, `xcrun simctl install booted App.app` over an installed app does the same; allow `xcrun` and pass the booted device's id.

Do not use `clearState: true` on the second launch. It wipes the data you came to check.

## Launch arguments for test doubles

Pass arguments from the test, and let a test build read them to swap a real service for a fake one.

```yaml
appId: com.example.app
tests:
  - name: Checkout with the payment stub
    steps:
      - launchApp:
          clearState: true
          arguments:
            paymentMode: stub
            apiBase: "https://staging.example.com"
            skipOnboarding: true
      - tap: { id: pay }
      - assertVisible: { text: "Payment accepted" }
```

On Android the app reads them as intent extras (`intent.getStringExtra("paymentMode")`). On iOS they arrive as `-paymentMode stub` and `UserDefaults.standard.string(forKey: "paymentMode")` reads them. Web and headless runs reject `arguments`. See [Launch arguments](DSL.md#launch-arguments).

Keep the switch in a debug or staging build. A release build that trusts launch arguments lets anyone point the app at another server.

## Not supported

These have no step today. Use a workaround, or test them by hand.

- **In-app purchases.** The store's purchase sheet is not driven. Test the purchase flow against a build that uses the store's test products, or a stub chosen by a launch argument as above, and test the sheet itself by hand.
- **Camera input.** There is no way to feed a picture or a video to the camera. Use a build that takes an image from a file or a launch argument in test mode.
