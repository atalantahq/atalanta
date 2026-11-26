// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

use std::collections::HashMap;

use atalanta_common::{Action, AtalantaError, Flow, Result, Step, TestCase, TestSuite};

pub fn resolve_flows(suite: &TestSuite) -> Result<Vec<TestCase>> {
    let flow_map: HashMap<&str, &Flow> = suite.flows.iter().map(|f| (f.id.as_str(), f)).collect();
    // Filled while inlining: every parameter name, from the call, else
    // the environment (`flow_env`); a name an `http` step captures is left
    // for the run unless the call passes it.
    let mut names = crate::env::flow_param_names(suite);
    names.extend(suite.config.flow_env.keys().cloned());
    names.retain(|n| !suite.config.captured_vars.contains(n));
    let params = Params {
        values: suite.config.flow_env.clone(),
        names,
    };

    suite
        .tests
        .iter()
        .map(|test| resolve_test_case(test, &flow_map, &params))
        .collect()
}

fn resolve_test_case(
    test: &TestCase,
    flow_map: &HashMap<&str, &Flow>,
    params: &Params,
) -> Result<TestCase> {
    let resolved_steps = resolve_steps(
        &test.steps,
        flow_map,
        &test.name,
        &mut Vec::new(),
        &mut 0,
        &mut 0,
        params,
    )?;
    Ok(TestCase {
        name: test.name.clone(),
        tags: test.tags.clone(),
        isolated: test.isolated,
        depends_on: test.depends_on.clone(),
        steps: resolved_steps,
        // Kept: the executor reads both from the resolved test, so dropping
        // them made a test's `verify:` never run (a silent pass).
        description: test.description.clone(),
        verify: test.verify,
    })
}

/// Deepest runFlow nesting accepted.
const MAX_FLOW_DEPTH: usize = 32;
/// Most steps one test may expand to (a 94-line suite of nested flows
/// expanded to tens of millions and needed 1.5 GB: VEL-209).
const MAX_EXPANDED_STEPS: usize = 100_000;

/// The parameter names `step` uses that `params` has no value for.
fn missing_params(step: &Step, params: &Params) -> String {
    let text = format!("{:?}", step.action);
    params
        .names
        .iter()
        .filter(|n| !params.values.contains_key(*n) && text.contains(&format!("${{{n}}}")))
        .map(|n| format!("${{{n}}}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `runFlow: { env }` parameters in force while a flow's steps are
/// inlined: this call's, on top of its caller's, on top of the
/// environment's; and every parameter name the suite uses (a flow step
/// naming one with no value anywhere is an error, never a literal `${NAME}`
/// typed into the app).
#[derive(Default)]
struct Params {
    values: HashMap<String, String>,
    names: std::collections::BTreeSet<String>,
}

/// Inline `runFlow` steps. `stack` holds the flows being expanded: a flow
/// that (indirectly) runs itself is an error, not a stack overflow.
/// `blocks` numbers the test's optional `runFlow` blocks. Inside a flow,
/// each step gets `params` filled in, so a call's parameters reach its flow
/// (and the flows it runs) and nothing else.
fn resolve_steps<'a>(
    steps: &[Step],
    flow_map: &HashMap<&str, &'a Flow>,
    test_name: &str,
    stack: &mut Vec<&'a str>,
    blocks: &mut u32,
    calls: &mut usize,
    params: &Params,
) -> Result<Vec<Step>> {
    let mut resolved = Vec::new();

    for step in steps {
        // Inside a flow: this call's parameters (the runFlow steps here too,
        // so a nested call's values can use them).
        let bound;
        let step = if stack.is_empty() || params.names.is_empty() {
            step
        } else {
            let flow = stack.last().copied().unwrap_or_default();
            bound = crate::env::bind_step(step, &params.values, &params.names).map_err(|_| {
                AtalantaError::Config(format!(
                    "flow '{flow}' in test '{test_name}' uses a runFlow parameter this call \
                     doesn't pass ({}); add it to the runFlow's env",
                    missing_params(step, params)
                ))
            })?;
            bound.as_ref().unwrap_or(step)
        };
        match &step.action {
            Action::RunFlow { flow_id, env } => {
                let flow = *flow_map.get(flow_id.as_str()).ok_or_else(|| {
                    AtalantaError::UnknownFlowRef {
                        flow_id: flow_id.clone(),
                        test_name: test_name.to_string(),
                    }
                })?;
                if stack.contains(&flow.id.as_str()) {
                    let mut cycle: Vec<&str> = stack.clone();
                    cycle.push(&flow.id);
                    return Err(AtalantaError::Config(format!(
                        "runFlow cycle in test '{test_name}': {}",
                        cycle.join(" -> ")
                    )));
                }
                if stack.len() >= MAX_FLOW_DEPTH {
                    return Err(AtalantaError::Config(format!(
                        "runFlow nesting in test '{test_name}' is deeper than {MAX_FLOW_DEPTH} \
                         ({} -> {})",
                        stack.join(" -> "),
                        flow.id
                    )));
                }
                // This call's parameters on top of the caller's: a nested
                // flow sees its caller's unless it passes its own.
                let mut call = Params {
                    values: params.values.clone(),
                    names: params.names.clone(),
                };
                for (name, value) in env {
                    if atalanta_common::redact::is_secret_name(name) {
                        atalanta_common::redact::register_secret(value);
                    }
                    call.values.insert(name.clone(), value.clone());
                    call.names.insert(name.clone());
                }
                // Flows with no steps add nothing to the step count, so
                // nested calls of them were never stopped by the step cap
                // below and multiplied into hours of work: count the calls.
                *calls += 1;
                if *calls > MAX_EXPANDED_STEPS {
                    return Err(AtalantaError::Config(format!(
                        "test '{test_name}' makes more than {MAX_EXPANDED_STEPS} runFlow \
                         calls (nested flows that each run the next several times multiply)"
                    )));
                }
                stack.push(&flow.id);
                let mut inner = resolve_steps(
                    &flow.steps,
                    flow_map,
                    test_name,
                    stack,
                    blocks,
                    calls,
                    &call,
                )?;
                stack.pop();
                // `optional: true` on runFlow: the inlined steps are one
                // block, abandoned at its first failure (D-12, M2: making
                // each step optional ran the rest of a flow that wasn't
                // there against the real screen).
                let block = step.modifiers.optional.then(|| {
                    *blocks += 1;
                    (*blocks, flow.id.clone())
                });
                // `when:` on runFlow: one block, its condition checked once
                // before its first step.
                let when_block = step.modifiers.when.clone().map(|c| {
                    *blocks += 1;
                    (*blocks, c)
                });
                // The runFlow step's own `timeoutMs` and `settle:` reach the
                // steps it inlines, unless a step sets its own (VEL-216:
                // they were accepted and silently dropped).
                for s in &mut inner {
                    if s.timeout_ms.is_none() {
                        s.timeout_ms = step.timeout_ms;
                    }
                    if s.settle.is_none() {
                        s.settle = step.settle.clone();
                    }
                    if let Some(b) = &block {
                        // Outermost first: nested blocks were added already.
                        s.modifiers.optional_flows.insert(0, b.clone());
                    }
                    if let Some(b) = &when_block {
                        s.modifiers.when_flows.insert(0, b.clone());
                    }
                }
                if resolved.len() + inner.len() > MAX_EXPANDED_STEPS {
                    return Err(AtalantaError::Config(format!(
                        "test '{test_name}' expands to more than {MAX_EXPANDED_STEPS} steps \
                         through runFlow (VEL-209: a few nested flows that each run the \
                         next several times multiply)"
                    )));
                }
                resolved.extend(inner);
            }
            Action::Repeat {
                times,
                while_,
                steps: body,
            } => {
                let body = resolve_steps(body, flow_map, test_name, stack, blocks, calls, params)?;
                resolved.push(Step {
                    action: Action::Repeat {
                        times: *times,
                        while_: while_.clone(),
                        steps: body,
                    },
                    ..step.clone()
                });
            }
            _ => {
                resolved.push(step.clone());
            }
        }
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atalanta_common::{Selector, SuiteConfig};

    fn step(action: Action) -> Step {
        Step {
            action,
            timeout_ms: None,
            settle: None,
            source: None,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn resolve_inlines_flow_steps() {
        let suite = TestSuite {
            app_id: "com.test".to_string(),
            config: SuiteConfig::default(),
            flows: vec![Flow {
                id: "login".to_string(),
                steps: vec![
                    step(Action::Tap {
                        selector: Selector::Id("username".to_string()),
                    }),
                    step(Action::InputText {
                        selector: Selector::Id("username".to_string()),
                        text: "user".to_string(),
                    }),
                    step(Action::Tap {
                        selector: Selector::Id("submit".to_string()),
                    }),
                ],
            }],
            tests: vec![TestCase {
                name: "test1".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![
                    step(Action::LaunchApp {
                        app_id: "com.test".to_string(),
                        clear_state: true,
                        arguments: Default::default(),
                    }),
                    step(Action::RunFlow {
                        flow_id: "login".to_string(),
                        env: Default::default(),
                    }),
                    step(Action::AssertVisible {
                        selector: Selector::Text("Dashboard".to_string()),
                    }),
                ],
                description: None,
                verify: None,
            }],
        };

        let resolved = resolve_flows(&suite).unwrap();
        assert_eq!(resolved.len(), 1);
        // 1 launchApp + 3 login steps + 1 assertVisible = 5
        assert_eq!(resolved[0].steps.len(), 5);
        // No RunFlow actions remain
        for step in &resolved[0].steps {
            assert!(!matches!(step.action, Action::RunFlow { .. }));
        }
    }

    #[test]
    fn resolving_keeps_a_tests_verify_and_description() {
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows: vec![],
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![step(Action::Tap {
                    selector: Selector::Text("Go".to_string()),
                })],
                description: Some("the order is paid".to_string()),
                verify: Some(atalanta_common::VerifyLevel::Strict),
            }],
        };
        let resolved = resolve_flows(&suite).unwrap();
        assert_eq!(
            resolved[0].verify,
            Some(atalanta_common::VerifyLevel::Strict)
        );
        assert_eq!(
            resolved[0].description.as_deref(),
            Some("the order is paid")
        );
    }

    #[test]
    fn an_optional_run_flow_makes_its_steps_one_optional_block() {
        let mut run = step(Action::RunFlow {
            flow_id: "promo".to_string(),
            env: Default::default(),
        });
        run.modifiers.optional = true;
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows: vec![Flow {
                id: "promo".to_string(),
                steps: vec![step(Action::Tap {
                    selector: Selector::Text("Close".to_string()),
                })],
            }],
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![run],
                description: None,
                verify: None,
            }],
        };
        let resolved = resolve_flows(&suite).unwrap();
        // M2: a block, not steps that are each optional.
        let m = &resolved[0].steps[0].modifiers;
        assert!(!m.optional);
        assert_eq!(m.optional_flows, vec![(1, "promo".to_string())]);
    }

    #[test]
    fn nested_optional_flows_are_separate_blocks_outermost_first() {
        let opt = |id: &str| {
            let mut s = step(Action::RunFlow {
                flow_id: id.to_string(),
                env: Default::default(),
            });
            s.modifiers.optional = true;
            s
        };
        let tap = |t: &str| {
            step(Action::Tap {
                selector: Selector::Text(t.to_string()),
            })
        };
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows: vec![
                Flow {
                    id: "outer".to_string(),
                    steps: vec![tap("A"), opt("inner"), tap("C")],
                },
                Flow {
                    id: "inner".to_string(),
                    steps: vec![tap("B")],
                },
            ],
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![opt("outer"), opt("inner"), tap("D")],
                description: None,
                verify: None,
            }],
        };
        let steps = &resolve_flows(&suite).unwrap()[0].steps;
        let blocks: Vec<Vec<u32>> = steps
            .iter()
            .map(|s| s.modifiers.optional_flows.iter().map(|b| b.0).collect())
            .collect();
        // outer = 2 (numbered after the inner block it holds), the inner
        // run inside it = 1, the second inner run = 3.
        assert_eq!(blocks, vec![vec![2], vec![2, 1], vec![2], vec![3], vec![]]);
    }

    #[test]
    fn when_run_flow_gives_each_inlined_step_one_when_flow_block() {
        let flow = |id: &str, sel: &str| Flow {
            id: id.to_string(),
            steps: vec![step(Action::Tap {
                selector: Selector::Text(sel.to_string()),
            })],
        };
        let mut call = step(Action::RunFlow {
            flow_id: "promo".to_string(),
            env: Default::default(),
        });
        call.modifiers.when = Some(atalanta_common::Condition {
            visible: Some(Selector::Text("Pay".into())),
            not_visible: None,
            platform: None,
        });
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows: vec![flow("promo", "Close")],
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![call],
                description: None,
                verify: None,
            }],
        };
        let resolved = resolve_flows(&suite).unwrap();
        let steps = &resolved[0].steps;
        assert_eq!(steps.len(), 1);
        let m = &steps[0].modifiers;
        // One when_flows entry, carrying the condition; the step's own when stays empty.
        assert_eq!(m.when_flows.len(), 1);
        assert_eq!(m.when_flows[0].0, 1);
        assert_eq!(
            m.when_flows[0].1.visible,
            Some(Selector::Text("Pay".into()))
        );
        assert_eq!(m.when, None);
    }

    #[test]
    fn nested_when_run_flows_are_outermost_first() {
        // Flow "outer" inlines flow "inner" with a `when:`; the test calls
        // "outer" with its own `when:`.
        let mut inner_call = step(Action::RunFlow {
            flow_id: "inner".to_string(),
            env: Default::default(),
        });
        inner_call.modifiers.when = Some(atalanta_common::Condition {
            visible: Some(Selector::Text("Close".into())),
            not_visible: None,
            platform: None,
        });
        let mut outer_body = vec![step(Action::Tap {
            selector: Selector::Text("A".into()),
        })];
        outer_body.push(inner_call);
        let flows = vec![
            Flow {
                id: "outer".to_string(),
                steps: outer_body,
            },
            Flow {
                id: "inner".to_string(),
                steps: vec![step(Action::Tap {
                    selector: Selector::Text("B".into()),
                })],
            },
        ];
        let mut outer_call = step(Action::RunFlow {
            flow_id: "outer".to_string(),
            env: Default::default(),
        });
        outer_call.modifiers.when = Some(atalanta_common::Condition {
            visible: Some(Selector::Text("Pay".into())),
            not_visible: None,
            platform: None,
        });
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows,
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![outer_call],
                description: None,
                verify: None,
            }],
        };
        let steps = &resolve_flows(&suite).unwrap()[0].steps;
        let blocks: Vec<Vec<u32>> = steps
            .iter()
            .map(|s| s.modifiers.when_flows.iter().map(|b| b.0).collect())
            .collect();
        // outer block = 2 (added after inner's block = 1), inner's steps carry
        // both, outermost first.
        assert_eq!(blocks, vec![vec![2], vec![2, 1]]);
    }

    #[test]
    fn optional_and_when_run_flows_get_different_block_ids() {
        let flow = |id: &str, sel: &str| Flow {
            id: id.to_string(),
            steps: vec![step(Action::Tap {
                selector: Selector::Text(sel.to_string()),
            })],
        };
        let mut optional = step(Action::RunFlow {
            flow_id: "promo".to_string(),
            env: Default::default(),
        });
        optional.modifiers.optional = true;
        let mut when_call = step(Action::RunFlow {
            flow_id: "promo".to_string(),
            env: Default::default(),
        });
        when_call.modifiers.when = Some(atalanta_common::Condition {
            visible: Some(Selector::Text("Pay".into())),
            not_visible: None,
            platform: None,
        });
        let suite = TestSuite {
            app_id: "a".to_string(),
            config: SuiteConfig::default(),
            flows: vec![flow("promo", "Close")],
            tests: vec![TestCase {
                name: "t".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![optional, when_call],
                description: None,
                verify: None,
            }],
        };
        let steps = &resolve_flows(&suite).unwrap()[0].steps;
        // Each runFlow block gets its own id; both blocks contain the same inlined
        // step (from flow "promo"), which therefore carries both ids.
        let ids: Vec<Vec<u32>> = steps
            .iter()
            .map(|s| {
                s.modifiers
                    .when_flows
                    .iter()
                    .map(|b| b.0)
                    .chain(s.modifiers.optional_flows.iter().map(|b| b.0))
                    .collect()
            })
            .collect();
        assert_eq!(ids, vec![vec![1], vec![2]]);
        assert_eq!(
            steps[0].modifiers.optional_flows,
            vec![(1, "promo".to_string())]
        );
        assert_eq!(
            steps[1].modifiers.when_flows,
            vec![(
                2,
                atalanta_common::Condition {
                    visible: Some(Selector::Text("Pay".into())),
                    not_visible: None,
                    platform: None,
                }
            )]
        );
    }

    #[test]
    fn resolve_nested_flows() {
        let suite = TestSuite {
            app_id: "com.test".to_string(),
            config: SuiteConfig::default(),
            flows: vec![
                Flow {
                    id: "setup".to_string(),
                    steps: vec![step(Action::LaunchApp {
                        app_id: "com.test".to_string(),
                        clear_state: true,
                        arguments: Default::default(),
                    })],
                },
                Flow {
                    id: "login".to_string(),
                    steps: vec![
                        step(Action::RunFlow {
                            flow_id: "setup".to_string(),
                            env: Default::default(),
                        }),
                        step(Action::Tap {
                            selector: Selector::Id("login".to_string()),
                        }),
                    ],
                },
            ],
            tests: vec![TestCase {
                name: "test1".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![step(Action::RunFlow {
                    flow_id: "login".to_string(),
                    env: Default::default(),
                })],
                description: None,
                verify: None,
            }],
        };

        let resolved = resolve_flows(&suite).unwrap();
        assert_eq!(resolved[0].steps.len(), 2);
        assert!(matches!(
            resolved[0].steps[0].action,
            Action::LaunchApp { .. }
        ));
        assert!(matches!(resolved[0].steps[1].action, Action::Tap { .. }));
    }

    #[test]
    fn resolve_unknown_flow_fails() {
        let suite = TestSuite {
            app_id: "com.test".to_string(),
            config: SuiteConfig::default(),
            flows: vec![],
            tests: vec![TestCase {
                name: "test1".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![step(Action::RunFlow {
                    flow_id: "missing".to_string(),
                    env: Default::default(),
                })],
                description: None,
                verify: None,
            }],
        };

        let err = resolve_flows(&suite).unwrap_err();
        assert!(matches!(err, AtalantaError::UnknownFlowRef { .. }));
    }

    #[test]
    fn resolve_preserves_non_flow_steps() {
        let suite = TestSuite {
            app_id: "com.test".to_string(),
            config: SuiteConfig::default(),
            flows: vec![],
            tests: vec![TestCase {
                name: "test1".to_string(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![
                    step(Action::Wait { ms: 100 }),
                    step(Action::Screenshot { filename: None }),
                ],
                description: None,
                verify: None,
            }],
        };

        let resolved = resolve_flows(&suite).unwrap();
        assert_eq!(resolved[0].steps.len(), 2);
    }

    #[test]
    fn resolve_preserves_metadata() {
        let suite = TestSuite {
            app_id: "com.test".to_string(),
            config: SuiteConfig::default(),
            flows: vec![],
            tests: vec![TestCase {
                name: "my test".to_string(),
                tags: vec!["smoke".to_string()],
                isolated: true,
                depends_on: vec![],
                steps: vec![step(Action::Wait { ms: 100 })],
                description: None,
                verify: None,
            }],
        };

        let resolved = resolve_flows(&suite).unwrap();
        assert_eq!(resolved[0].name, "my test");
        assert_eq!(resolved[0].tags, vec!["smoke"]);
        assert!(resolved[0].isolated);
    }

    #[test]
    fn a_flow_that_runs_itself_is_an_error_not_a_crash() {
        let yaml = "appId: x\nflows:\n  - id: a\n    steps:\n      - runFlow: b\n  - id: b\n    steps:\n      - runFlow: a\ntests:\n  - name: t\n    steps:\n      - runFlow: a\n";
        let suite = crate::parser::parse_suite_from_str(yaml).unwrap();
        let err = resolve_flows(&suite).unwrap_err().to_string();
        assert!(err.contains("a -> b -> a"), "{err}");
    }

    #[test]
    fn run_flow_modifiers_reach_the_inlined_steps() {
        // VEL-216 / P8.
        let tap = |t: &str| {
            step(Action::Tap {
                selector: Selector::Text(t.into()),
            })
        };
        let mut own = tap("B");
        own.timeout_ms = Some(9);
        let flow = Flow {
            id: "f".into(),
            steps: vec![tap("A"), own],
        };
        let mut run = step(Action::RunFlow {
            flow_id: "f".into(),
            env: Default::default(),
        });
        run.timeout_ms = Some(5000);
        run.settle = Some(atalanta_common::StepSettle {
            skip: true,
            ..Default::default()
        });
        let suite = TestSuite {
            app_id: "a".into(),
            config: SuiteConfig::default(),
            flows: vec![flow],
            tests: vec![TestCase {
                name: "t".into(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![run],
                description: None,
                verify: None,
            }],
        };
        let steps = &resolve_flows(&suite).unwrap()[0].steps;
        assert_eq!(steps[0].timeout_ms, Some(5000));
        assert!(steps[0].settle.as_ref().unwrap().skip);
        assert_eq!(steps[1].timeout_ms, Some(9));
    }

    #[test]
    fn a_runaway_expansion_is_an_error() {
        // VEL-209: 7 flows each running the next 10 times = 10^6 steps.
        let mut flows = vec![Flow {
            id: "f0".into(),
            steps: vec![step(Action::Wait { ms: 1 })],
        }];
        for i in 1..7 {
            flows.push(Flow {
                id: format!("f{i}"),
                steps: (0..10)
                    .map(|_| {
                        step(Action::RunFlow {
                            flow_id: format!("f{}", i - 1),
                            env: Default::default(),
                        })
                    })
                    .collect(),
            });
        }
        let suite = TestSuite {
            app_id: "a".into(),
            config: SuiteConfig::default(),
            flows,
            tests: vec![TestCase {
                name: "t".into(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![step(Action::RunFlow {
                    flow_id: "f6".into(),
                    env: Default::default(),
                })],
                description: None,
                verify: None,
            }],
        };
        let e = resolve_flows(&suite).unwrap_err();
        assert!(e.to_string().contains("100000"), "{e}");
    }

    #[test]
    fn nested_calls_of_empty_flows_are_an_error_too() {
        // Six levels of ten calls each is 10^6 calls of a flow with no
        // steps: no step to count, so the step cap never fired.
        let mut flows = vec![Flow {
            id: "f0".into(),
            steps: vec![],
        }];
        for i in 1..7 {
            flows.push(Flow {
                id: format!("f{i}"),
                steps: (0..10)
                    .map(|_| {
                        step(Action::RunFlow {
                            flow_id: format!("f{}", i - 1),
                            env: Default::default(),
                        })
                    })
                    .collect(),
            });
        }
        let suite = TestSuite {
            app_id: "a".into(),
            config: SuiteConfig::default(),
            flows,
            tests: vec![TestCase {
                name: "t".into(),
                tags: vec![],
                isolated: false,
                depends_on: vec![],
                steps: vec![step(Action::RunFlow {
                    flow_id: "f6".into(),
                    env: Default::default(),
                })],
                description: None,
                verify: None,
            }],
        };
        let e = resolve_flows(&suite).unwrap_err();
        assert!(e.to_string().contains("runFlow calls"), "{e}");
    }

    /// Parse, interpolate with `env` as the environment, resolve.
    #[test]
    fn a_run_flow_inside_a_repeat_is_inlined_there() {
        let tests = resolved(
            "appId: a\nflows:\n  - id: add\n    steps:\n      - tap: { text: Add }\n      - tap: { text: Ok }\ntests:\n  - name: t\n    steps:\n      - repeat:\n          times: 2\n          steps:\n            - runFlow: add\n              when: { visible: { text: Add } }\n",
            &[],
        )
        .unwrap();
        let Action::Repeat { steps, .. } = &tests[0].steps[0].action else {
            panic!("{:?}", tests[0].steps[0].action)
        };
        let tapped: Vec<_> = steps
            .iter()
            .map(|s| match &s.action {
                Action::Tap { selector } => selector.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            tapped,
            [Selector::Text("Add".into()), Selector::Text("Ok".into())]
        );
        assert!(steps.iter().all(|s| s.modifiers.when_flows.len() == 1));
    }

    fn resolved(yaml: &str, env: &[(&str, &str)]) -> Result<Vec<TestCase>> {
        let mut suite = crate::parser::parse_suite_from_str(yaml)?;
        let env: HashMap<String, String> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        crate::env::interpolate_suite(&mut suite, &env)?;
        resolve_flows(&suite)
    }

    fn typed(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .filter_map(|s| match &s.action {
                Action::InputText { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    const FLOWS: &str = r#"
appId: com.example
flows:
  - id: login
    steps:
      - inputText: { selector: { id: user }, text: "${VEL_TEST_USER}" }
      - runFlow: greet
  - id: greet
    steps:
      - inputText: { selector: { id: hi }, text: "hello ${VEL_TEST_USER}" }
"#;

    const WRAP: &str = r#"  - id: wrap
    steps:
      - runFlow: { flow: login, env: { VEL_TEST_USER: "inner-${OUTER}" } }
"#;

    #[test]
    fn a_runflow_parameter_reaches_its_flow_and_the_flows_it_runs_only() {
        let yaml = format!(
            "{FLOWS}tests:
  - name: t
    steps:
      - runFlow: {{ flow: login, env: {{ VEL_TEST_USER: qa@example.com }} }}
      - runFlow: {{ flow: login, env: {{ VEL_TEST_USER: 42 }} }}
      - inputText: {{ selector: {{ id: x }}, text: \"${{VEL_TEST_USER}}\" }}
"
        );
        // The test's own ${{VEL_TEST_USER}} still comes from the environment.
        let tests = resolved(&yaml, &[("VEL_TEST_USER", "from-env")]).unwrap();
        assert_eq!(
            typed(&tests[0].steps),
            [
                "qa@example.com",
                "hello qa@example.com",
                "42",
                "hello 42",
                "from-env"
            ]
        );
    }

    #[test]
    fn a_parameter_value_can_use_the_callers_parameters() {
        let yaml = format!(
            "{FLOWS}{WRAP}tests:
  - name: t
    steps:
      - runFlow: {{ flow: wrap, env: {{ OUTER: x }} }}
"
        );
        let tests = resolved(&yaml, &[]).unwrap();
        assert_eq!(typed(&tests[0].steps), ["inner-x", "hello inner-x"]);
    }

    #[test]
    fn a_flow_parameter_the_call_does_not_pass_is_an_error() {
        let yaml = format!(
            "{FLOWS}{WRAP}tests:
  - name: t
    steps:
      - runFlow: {{ flow: wrap, env: {{ OUTER: x }} }}
      - runFlow: greet
"
        );
        let e = resolved(&yaml, &[]).unwrap_err().to_string();
        assert!(
            e.contains("flow 'greet'") && e.contains("${VEL_TEST_USER}") && e.contains("env"),
            "{e}"
        );
    }

    /// A call that doesn't pass a parameter gets the environment's value,
    /// as any `${NAME}` would; it is an error only with no value anywhere.
    #[test]
    fn a_parameter_the_call_does_not_pass_comes_from_the_environment() {
        let yaml = format!(
            "{FLOWS}tests:
  - name: a
    steps:
      - runFlow: {{ flow: login, env: {{ VEL_TEST_USER: qa }} }}
  - name: b
    steps:
      - runFlow: greet
"
        );
        let tests = resolved(&yaml, &[("VEL_TEST_USER", "from-env")]).unwrap();
        assert_eq!(typed(&tests[0].steps), ["qa", "hello qa"]);
        assert_eq!(typed(&tests[1].steps), ["hello from-env"]);
    }

    /// The names in a parameter's default are filled from the environment
    /// too (`${P:-${ENV}}` typed `${ENV}` literally).
    #[test]
    fn a_parameter_default_reads_the_environment() {
        let yaml = r#"
appId: com.example
flows:
  - id: f
    steps:
      - inputText: { selector: { id: a }, text: "${VEL_TEST_P:-${VEL_TEST_DEFAULT}}" }
tests:
  - name: passes
    steps:
      - runFlow: { flow: f, env: { VEL_TEST_P: given } }
  - name: falls_back
    steps:
      - runFlow: f
"#;
        let tests = resolved(yaml, &[("VEL_TEST_DEFAULT", "guest")]).unwrap();
        assert_eq!(typed(&tests[0].steps), ["given"]);
        assert_eq!(typed(&tests[1].steps), ["guest"]);
    }

    /// A name one call passes and another flow captures with `http`: the
    /// capturing flow keeps its `${TOKEN}` for the run (the whole suite
    /// failed to load).
    #[test]
    fn a_captured_name_is_not_a_missing_parameter() {
        let yaml = r#"
appId: com.example
flows:
  - id: login
    steps:
      - http: { method: POST, url: "https://example.test/login", capture: { VEL_TEST_TOKEN: "$.token" } }
      - inputText: { selector: { id: t }, text: "${VEL_TEST_TOKEN}" }
  - id: profile
    steps:
      - inputText: { selector: { id: p }, text: "${VEL_TEST_TOKEN}" }
tests:
  - name: a
    steps:
      - runFlow: { flow: profile, env: { VEL_TEST_TOKEN: given } }
  - name: b
    steps:
      - runFlow: login
"#;
        let tests = resolved(yaml, &[]).unwrap();
        assert_eq!(typed(&tests[0].steps), ["given"]);
        assert_eq!(typed(&tests[1].steps), ["${VEL_TEST_TOKEN}"]);
    }

    #[test]
    fn flows_without_parameters_resolve_as_before() {
        let yaml = r#"
appId: com.example
flows:
  - id: f
    steps:
      - inputText: { selector: { id: a }, text: "${NAME}" }
tests:
  - name: t
    steps:
      - runFlow: { flowId: f }
"#;
        let tests = resolved(yaml, &[("NAME", "env-value")]).unwrap();
        assert_eq!(typed(&tests[0].steps), ["env-value"]);
    }

    #[test]
    fn a_secret_named_parameter_value_is_masked() {
        let yaml = format!(
            "{FLOWS}tests:
  - name: t
    steps:
      - runFlow: {{ flow: login, env: {{ VEL_TEST_USER: a, LOGIN_PASSWORD: s3cr3t-param-value }} }}
"
        );
        resolved(&yaml, &[]).unwrap();
        assert!(
            !atalanta_common::redact::redact("x s3cr3t-param-value y").contains("s3cr3t"),
            "registered for masking"
        );
    }
}
