// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Review MINOR 10: focus that stays inside a cross-origin frame after the
//! click of an `inputText` is focus the click didn't move, against a real
//! headless Chrome and a two-origin page.

mod common;

use atalanta_common::PlatformDriver;
use common::{driver, find, serve};

const CARD_FIELD: &str = r#"<!doctype html><html><body style="margin:0">
<input id="n" style="width:300px;height:60px"></body></html>"#;

/// Waits until the page itself reports the card frame as its focused
/// element. The browser moves the focus into a cross-origin frame at once,
/// but tells the page's renderer a moment later (on a loaded machine, a
/// long moment): a step that asks "which frame holds the focus" before
/// that sees none, and has nothing to refuse.
async fn wait_page_sees_frame_focus(d: &atalanta_web::WebDriver) {
    assert!(
        common::eventually(|| async {
            d.debug_eval_main("document.activeElement && document.activeElement.tagName")
                .await
                .is_ok_and(|v| v == "IFRAME")
        })
        .await,
        "the page never saw the focus move into the card frame"
    );
}

#[tokio::test]
async fn focus_left_in_a_card_frame_fails_the_next_input_text() {
    require_chrome!();
    let inner = serve(&[("/card.html", CARD_FIELD)]);
    let port = inner.rsplit(':').next().unwrap();
    // `localhost` vs the outer page's 127.0.0.1: another origin. "Name" is
    // a custom widget that ignores clicks and takes no focus.
    let page = format!(
        "<!doctype html><html><body style=\"margin:0\"><iframe id=\"card\" \
         src=\"http://localhost:{port}/card.html\" style=\"width:320px;height:80px;border:0\"></iframe>\
         <div id=\"name\" onmousedown=\"event.preventDefault()\" style=\"width:300px;height:40px\">Name</div></body></html>"
    );
    let outer = serve(&[("/p.html", page.as_str())]);
    let d = driver(vec![]).await;
    d.launch_app("web", &format!("{outer}/p.html"), false)
        .await
        .unwrap();
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame never loaded"
    );
    // Into the card: the frame takes the focus, unknown inside, allowed.
    let card = find(&d, "#card").await;
    d.input_text("web", &card, "4242").await.unwrap();
    wait_page_sees_frame_focus(&d).await;
    // Into "Name": the focus stays in the card frame; typing would go into
    // the card number. Before the fix this passed.
    let name = find(&d, "#name").await;
    let err = d
        .input_text("web", &name, "Ada")
        .await
        .expect_err("focus stayed in the card frame");
    assert!(err.to_string().contains("iframe"), "{err}");
    // Into the card again: the target is the frame itself, allowed.
    d.input_text("web", &card, "4242").await.unwrap();
    d.cleanup().await;
}

/// review-i1-i3 M2: a Stripe-like card widget, targeted by its container
/// on the page (`div#card-element`) whose field lives in a cross-origin
/// <iframe> filling it. The second `inputText` finds the focus still in
/// that frame, which is the target's own: typing is allowed. Before, it
/// failed "the focus is on <iframe>".
#[tokio::test]
async fn two_input_texts_into_a_card_widget_container() {
    require_chrome!();
    let inner = serve(&[("/card.html", CARD_FIELD)]);
    let port = inner.rsplit(':').next().unwrap();
    let page = format!(
        "<!doctype html><html><body style=\"margin:0\">\
         <div id=\"card-element\" style=\"width:320px;height:80px;padding:4px;border:1px solid #ccc\">\
         <iframe src=\"http://localhost:{port}/card.html\" style=\"width:320px;height:80px;border:0\"></iframe>\
         </div></body></html>"
    );
    let outer = serve(&[("/p.html", page.as_str())]);
    let d = driver(vec![]).await;
    d.launch_app("web", &format!("{outer}/p.html"), false)
        .await
        .unwrap();
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame never loaded"
    );
    let card = find(&d, "#card-element").await;
    d.input_text("web", &card, "4242").await.unwrap();
    let card = find(&d, "#card-element").await;
    d.input_text("web", &card, " 4242").await.unwrap();
    // A lookup in the card frame gives up on a frame that is slow to
    // answer (a loaded machine): ask until it does.
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame went quiet"
    );
    let field = find(&d, "#n").await;
    assert!(field.platform_id.starts_with('@'), "{}", field.platform_id);
    assert_eq!(
        d.get_element_text("web", &field).await.unwrap(),
        "4242 4242"
    );
    d.cleanup().await;
}

/// review-fi2 F6: a container that cancels its mousedown and holds a card
/// frame in its top part, the focus left in that frame by an earlier
/// step. `inputText` on the container clicks its centre, beside the
/// frame: the focus doesn't move, and typing would go into the card
/// field. It is refused. Before, holding the <iframe> was enough.
#[tokio::test]
async fn a_container_clicked_beside_its_frame_does_not_take_the_frames_focus() {
    require_chrome!();
    let inner = serve(&[("/card.html", CARD_FIELD)]);
    let port = inner.rsplit(':').next().unwrap();
    let page = format!(
        "<!doctype html><html><body style=\"margin:0\">\
         <div id=\"wrap\" onmousedown=\"event.preventDefault()\" style=\"width:320px;height:260px\">\
         <iframe id=\"card\" src=\"http://localhost:{port}/card.html\" style=\"display:block;width:320px;height:80px;border:0\"></iframe>\
         </div></body></html>"
    );
    let outer = serve(&[("/p.html", page.as_str())]);
    let d = driver(vec![]).await;
    d.launch_app("web", &format!("{outer}/p.html"), false)
        .await
        .unwrap();
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame never loaded"
    );
    let card = find(&d, "#card").await;
    d.input_text("web", &card, "4242").await.unwrap();
    wait_page_sees_frame_focus(&d).await;
    let wrap = find(&d, "#wrap").await;
    let err = d
        .input_text("web", &wrap, "99")
        .await
        .expect_err("the click beside the frame moved no focus");
    assert!(err.to_string().contains("iframe"), "{err}");
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame went quiet"
    );
    let field = find(&d, "#n").await;
    assert_eq!(d.get_element_text("web", &field).await.unwrap(), "4242");
    d.cleanup().await;
}

/// A card frame found but not painted yet (its stylesheet is slow, as
/// any frame is on a loaded machine): the browser can't hit-test it and
/// gives the click to the page's <iframe>, and text typed after it goes
/// nowhere. `inputText` fails on such a click instead of passing with the
/// text lost, and works once the frame is up.
#[tokio::test]
async fn a_click_on_a_card_frame_not_painted_yet_is_not_typed_into_nothing() {
    require_chrome!();
    let card = r#"<!doctype html><html><head><link rel="stylesheet" href="/slow.css"></head>
<body style="margin:0"><input id="n" style="width:300px;height:60px"></body></html>"#;
    // `/slow…` answers after 3 s.
    let inner = serve(&[("/card.html", card), ("/slow.css", "body{}")]);
    let port = inner.rsplit(':').next().unwrap();
    // Added after the page's load, so the launch doesn't wait for it.
    let page = format!(
        "<!doctype html><html><body style=\"margin:0\">\
         <div id=\"card-element\" style=\"width:320px;height:80px;padding:4px\"></div>\
         <script>addEventListener('load', () => {{ const f = document.createElement('iframe'); \
         f.src = 'http://localhost:{port}/card.html'; f.style.cssText = 'width:320px;height:80px;border:0'; \
         document.getElementById('card-element').appendChild(f); }});</script></body></html>"
    );
    let outer = serve(&[("/p.html", page.as_str())]);
    let d = driver(vec![]).await;
    d.launch_app("web", &format!("{outer}/p.html"), false)
        .await
        .unwrap();
    assert!(
        common::wait_found(&d, "#n").await,
        "the card frame never loaded"
    );
    let card = find(&d, "#card-element").await;
    let field = find(&d, "#n").await;
    // On a loaded machine the frame may be up by the time of the click.
    if let Err(err) = d.input_text("web", &card, "4242").await {
        assert!(err.to_string().contains("never reached the frame"), "{err}");
        assert_eq!(d.get_element_text("web", &field).await.unwrap(), "");
        assert!(
            common::eventually_for(std::time::Duration::from_secs(15), || async {
                d.input_text("web", &card, "4242").await.is_ok()
            })
            .await,
            "the frame never took the click"
        );
    }
    assert_eq!(d.get_element_text("web", &field).await.unwrap(), "4242");
    d.cleanup().await;
}
