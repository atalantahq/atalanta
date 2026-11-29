# Flutter testbed app

A tiny Flutter app used to prove Atalanta works on a real Flutter app on an iOS
simulator. Atalanta drives it through the native iOS driver, which reads
Flutter's Semantics tree (no Dart bridge needed on a device — see
`docs/DRIVERS.md`).

## Build + run

```
./run.sh
```

It builds the app for the simulator (`flutter build ios --simulator --debug`),
installs it on a booted `iPhone 17 Pro` simulator and runs `tests/apps/flutter-testbed/testbed.yaml`
against it with Atalanta. Prints `PASS` / `FAIL` and exits with the suite's code.

## Suite

`testbed.yaml` has three tests: `type_and_submit`, `scroll_to_item_40`,
`dialog_opens_and_closes`.
