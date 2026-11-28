// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! The Firefox driver (WebDriver BiDi) against a real headless Firefox.
//! Skips without one; `ATALANTA_TEST_FIREFOX=0` skips explicitly, and
//! `ATALANTA_TEST_STRICT=1` makes a missing Firefox fail.

mod common;

use atalanta_common::{Key, PlatformDriver, Selector};
use atalanta_web::firefox::{find_firefox, FirefoxConfig, FirefoxDriver};

const PAGE: &str = r#"<!doctype html><html><body>
<h1 id="title">Hello Firefox</h1>
<label>Name <input id="name" data-testid="name"></label>
<button id="go" onclick="document.getElementById('out').textContent='Hi '+document.getElementById('name').value">Greet</button>
<p id="out"></p>
<select id="fruit"><option>Apple</option><option>Banana</option></select>
<button id="later" onclick="setTimeout(()=>{const p=document.createElement('p');p.textContent='Arrived';document.body.appendChild(p)},300)">Later</button>
<button id="ask" onclick="document.getElementById('answer').textContent=confirm('Sure?')?'yes':'no'">Ask</button>
<p id="answer"></p>
<a href="/two">Next page</a>
<div style="height:3000px"></div>
<p id="bottom">Bottom line</p>
</body></html>"#;

const TWO: &str = r#"<!doctype html><html><body><h2>Page two</h2></body></html>"#;

fn driver() -> Option<FirefoxDriver> {
    if std::env::var("ATALANTA_TEST_FIREFOX").as_deref() == Ok("0") {
        return None;
    }
    if find_firefox().is_none() {
        assert!(
            std::env::var("ATALANTA_TEST_STRICT").as_deref() != Ok("1"),
            "no Firefox"
        );
        eprintln!("skipping: no Firefox");
        return None;
    }
    Some(FirefoxDriver::new(FirefoxConfig::default()))
}

fn text(t: &str) -> Selector {
    Selector::Text(t.into())
}

/// As a step's timeout does: look again until it's there.
async fn wait_for(d: &FirefoxDriver, t: &str) {
    for _ in 0..30 {
        if d.find_element("web", &text(t)).await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("{t:?} never appeared");
}

#[tokio::test]
async fn firefox_finds_taps_types_and_navigates() {
    let Some(d) = driver() else { return };
    let base = common::serve(&[("/", PAGE), ("/two", TWO)]);
    d.prepare("web").await.unwrap();
    d.launch_app("web", &format!("{base}/"), true)
        .await
        .unwrap();

    let title = d.find_element("web", &text("Hello Firefox")).await.unwrap();
    assert!(title.visible);

    let field = d
        .find_element("web", &Selector::Id("name".into()))
        .await
        .unwrap();
    d.input_text("web", &field, "Ada").await.unwrap();
    let go = d.find_element("web", &text("Greet")).await.unwrap();
    d.tap("web", &go).await.unwrap();
    let out = d
        .find_element("web", &Selector::Id("out".into()))
        .await
        .unwrap();
    assert_eq!(d.get_element_text("web", &out).await.unwrap(), "Hi Ada");

    d.clear_text("web", &field).await.unwrap();
    d.input_text("web", &field, "Grace").await.unwrap();
    let field = d
        .find_element("web", &Selector::Id("name".into()))
        .await
        .unwrap();
    assert_eq!(field.text.as_deref(), Some("Grace"));

    let fruit = d
        .find_element("web", &Selector::Id("fruit".into()))
        .await
        .unwrap();
    d.input_text("web", &fruit, "Banana").await.unwrap();
    let (ok, got) = d
        .element_text_matches("web", &fruit, "Banana")
        .await
        .unwrap();
    assert!(ok, "select reads {got}");

    let later = d.find_element("web", &text("Later")).await.unwrap();
    d.tap("web", &later).await.unwrap();
    assert!(d.settle_on_device("web", 30, 150, 2000).await.is_some());
    wait_for(&d, "Arrived").await;

    // confirm() is dismissed by default, and the page keeps answering.
    let ask = d.find_element("web", &text("Ask")).await.unwrap();
    d.tap("web", &ask).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let answer = d
        .find_element("web", &Selector::Id("answer".into()))
        .await
        .unwrap();
    assert_eq!(answer.text.as_deref(), Some("no"));

    let bottom = d.find_element("web", &text("Bottom line")).await.unwrap();
    assert!(!d.is_element_visible("web", &bottom).await.unwrap());
    for _ in 0..10 {
        if d.is_element_visible("web", &bottom).await.unwrap() {
            break;
        }
        d.scroll("web", atalanta_common::Direction::Up)
            .await
            .unwrap();
    }
    assert!(d.is_element_visible("web", &bottom).await.unwrap());

    let png = d.screenshot("web").await.unwrap();
    assert_eq!(&png[1..4], b"PNG");

    let link = d.find_element("web", &text("Next page")).await.unwrap();
    d.tap("web", &link).await.unwrap();
    wait_for(&d, "Page two").await;
    d.press_key("web", Key::Back).await.unwrap();
    wait_for(&d, "Hello Firefox").await;
    assert_eq!(
        d.current_url("web").await.as_deref(),
        Some(format!("{base}/").as_str())
    );

    d.navigate("web", "/two").await.unwrap();
    d.find_element("web", &text("Page two")).await.unwrap();

    d.cleanup().await;
}

#[tokio::test]
async fn firefox_back_with_no_history_fails() {
    let Some(d) = driver() else { return };
    let base = common::serve(&[("/", TWO)]);
    d.prepare("web").await.unwrap();
    d.launch_app("web", &format!("{base}/"), false)
        .await
        .unwrap();
    d.stop_app("web", "").await.unwrap();
    d.cleanup().await;
    let d = driver().unwrap();
    d.prepare("web").await.unwrap();
    let err = d.go_back("web").await.unwrap_err();
    assert!(err.to_string().contains("no earlier page"), "{err}");
    d.cleanup().await;
}
