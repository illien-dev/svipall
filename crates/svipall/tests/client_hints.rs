//! What a server is told about the browser, measured against the same browser telling the truth.
//!
//! The emulated tiers override the user agent and its client hints. Every value of that override
//! used to be written by hand, and four of them were values no build of Chrome sends: a made-up
//! brand that belongs to another major, a full version ending in `.0.0.0`, no form factor, and an
//! `Accept-Language` with its quality value twice. A site that reads them needs no fingerprint at
//! all. Here the binary itself is the reference, so a new Chrome cannot make the list stale.
mod support;

use serde_json::{json, Value};
use support::{Reply, Site};
use svipall::browser::{BrowserPool, BrowserTier, PageOpts};

const HINTS: &str = r#"navigator.userAgentData.getHighEntropyValues(
    ['fullVersionList','uaFullVersion','platformVersion','architecture','bitness','model','wow64','formFactors'])
    .then(v => JSON.stringify(v))"#;

async fn told(identity: &str, tier: BrowserTier) -> Option<(Value, String, String)> {
    let site = Site::start(vec![("/", Reply::html("<html><body>hello</body></html>"))]).await;
    let pool = BrowserPool::new(svipall_core::Config {
        browser_identity: identity.into(),
        ..Default::default()
    });
    if !pool.available() {
        eprintln!("SKIP: no browser");
        return None;
    }
    let opts = PageOpts {
        identity_seed: None,
        mobile: false,
        tier,
        profile_dir: None,
        proxy: None,
        visible: false,
    };
    let (_pooled, page) = pool.page(&opts).await.expect("open page");
    pool.navigate(&page, &site.url("/"))
        .await
        .expect("navigate");
    let out = page.evaluate(HINTS).await.expect("evaluate");
    let hints = serde_json::from_str(out.value().and_then(Value::as_str).unwrap()).unwrap();
    pool.close_page(page).await;
    pool.shutdown().await;
    Some((
        hints,
        site.header("/", "accept-language").unwrap_or_default(),
        site.header("/", "sec-ch-ua").unwrap_or_default(),
    ))
}

/// The made-up brand and its version, which only the major decides.
fn made_up(list: &Value) -> Option<&Value> {
    list.as_array()?
        .iter()
        .find(|b| b["brand"].as_str().is_some_and(|n| n.starts_with("Not")))
}

#[tokio::test]
async fn the_emulated_hints_are_the_ones_the_same_browser_sends() {
    support::isolate();
    let Some((native, _, _)) = told("native", BrowserTier::Stealth).await else {
        return;
    };
    for tier in [BrowserTier::Browser, BrowserTier::Stealth] {
        let (emulated, language, brands) = told("emulated", tier).await.unwrap();
        for key in [
            "platform",
            "platformVersion",
            "architecture",
            "bitness",
            "model",
            "wow64",
            "formFactors",
            "uaFullVersion",
            "mobile",
        ] {
            assert_eq!(emulated[key], native[key], "{key} at {tier:?}");
        }
        for key in ["brands", "fullVersionList"] {
            assert_eq!(
                made_up(&emulated[key]),
                made_up(&native[key]),
                "{key} at {tier:?}"
            );
            let own = |v: &Value| {
                v[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|b| b["brand"] == json!("Chromium"))
                    .cloned()
            };
            assert_eq!(own(&emulated), own(&native), "{key} at {tier:?}");
        }
        let grease = made_up(&native["brands"]).unwrap();
        assert!(
            brands.contains(&format!("{};v={}", grease["brand"], grease["version"])),
            "{brands} at {tier:?}"
        );
        assert_eq!(language, "en-US,en;q=0.9", "at {tier:?}");
    }
}
