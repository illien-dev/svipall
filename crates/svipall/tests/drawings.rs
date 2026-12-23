//! What a page reads back after it draws or plays something, on the tier that adds noise to both.
//!
//! The noise is there so this machine's rasteriser is not a name for it. It has to survive the two
//! questions any page can ask without knowing the right answer: is the same drawing the same when
//! read twice, and is a flat colour still that colour. It failed both, on every read.
mod support;

use serde_json::Value;
use support::{Reply, Site};
use svipall::browser::{Brand, BrowserPool, BrowserTier, PageOpts};

const ASK: &str = r#"(async () => {
  const text = (w, h) => {
    const c = document.createElement('canvas'); c.width = w; c.height = h;
    const x = c.getContext('2d');
    x.fillStyle = '#f60'; x.fillRect(10, 5, 90, 20);
    x.fillStyle = '#069'; x.font = '15px Arial'; x.fillText('Cwm fjordbank glyphs', 2, 17);
    return [c, x];
  };
  const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
  const blob = c => new Promise(r => c.toBlob(r)).then(b => b.arrayBuffer()).then(b => [...new Uint8Array(b)]);
  const decode = async url => {
    const i = new Image(); i.src = url; await i.decode();
    const c = document.createElement('canvas'); c.width = i.width; c.height = i.height;
    c.getContext('2d').drawImage(i, 0, 0); return c;
  };
  const [c, x] = text(240, 60);
  const one = [...x.getImageData(0, 0, 240, 60).data], two = [...x.getImageData(0, 0, 240, 60).data];
  const crop = x.getImageData(20, 4, 50, 20).data;
  const cut = [];
  for (let r = 0; r < 20; r++) for (let i = 0; i < 200; i++) cut.push(one[((r + 4) * 240 + 20) * 4 + i]);
  const u1 = c.toDataURL(), u2 = c.toDataURL();
  const png = await (await fetch(u1)).arrayBuffer().then(b => [...new Uint8Array(b)]);
  const after = [...x.getImageData(0, 0, 240, 60).data];
  const flat = document.createElement('canvas'); flat.width = 200; flat.height = 200;
  const f = flat.getContext('2d'); f.fillStyle = 'rgb(101,53,27)'; f.fillRect(0, 0, 200, 200);
  const px = f.getImageData(0, 0, 200, 200).data;
  let exact = true;
  for (let i = 0; i < px.length; i += 4) exact = exact && px[i] === 101 && px[i+1] === 53 && px[i+2] === 27 && px[i+3] === 255;
  const fresh = document.createElement('canvas'); fresh.toDataURL();
  const ac = new OfflineAudioContext(1, 5000, 44100);
  const silent = ac.createBuffer(1, 5000, 44100);
  const o = ac.createOscillator(); o.connect(ac.destination); o.start();
  const played = await ac.startRendering();
  const p1 = [...played.getChannelData(0)], p2 = [...played.getChannelData(0)];
  return JSON.stringify({
    pixels_twice: same(one, two), crop_agrees: same([...crop], cut), url_twice: u1 === u2,
    canvas_untouched: same(one, after), blob_is_the_url: same(await blob(c), png),
    flat_is_exact: exact, still_free: !!fresh.getContext('bitmaprenderer'),
    sound_twice: same(p1, p2), silence_is_silent: silent.getChannelData(0).every(v => v === 0),
  });
})()"#;

#[tokio::test]
async fn a_drawing_reads_the_same_twice_and_a_flat_colour_is_that_colour() {
    support::isolate();
    let site = Site::start(vec![("/", Reply::html("<html><body>hello</body></html>"))]).await;
    let pool = BrowserPool::new(svipall_core::Config::default());
    let Some(exe) = pool.executable() else {
        eprintln!("SKIP: no browser");
        return;
    };
    // A browser that adds noise of its own answers these questions its own way.
    if Brand::of(std::path::Path::new(&exe)) == Brand::SelfDefending {
        eprintln!("SKIP: {exe} alters drawings by itself");
        return;
    }
    let opts = PageOpts {
        identity_seed: Some(0xC0FFEE),
        mobile: false,
        tier: BrowserTier::Stealth,
        profile_dir: None,
        proxy: None,
        visible: false,
    };
    let (_pooled, page) = pool.page(&opts).await.expect("open page");
    pool.navigate(&page, &site.url("/"))
        .await
        .expect("navigate");
    let out = page.evaluate(ASK).await.expect("evaluate");
    let told: Value = serde_json::from_str(out.value().and_then(Value::as_str).unwrap()).unwrap();
    pool.close_page(page).await;
    pool.shutdown().await;
    let wrong: Vec<&String> = told
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, held)| **held != Value::Bool(true))
        .map(|(name, _)| name)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Two machines draw one thing two ways, or the noise is not doing what it is there for.
#[tokio::test]
async fn two_identities_do_not_draw_alike() {
    support::isolate();
    let site = Site::start(vec![("/", Reply::html("<html><body>hello</body></html>"))]).await;
    let pool = BrowserPool::new(svipall_core::Config::default());
    if !pool.available() {
        eprintln!("SKIP: no browser");
        return;
    }
    let mut drawn = Vec::new();
    for seed in [1u64, 0xC0FFEE] {
        let opts = PageOpts {
            identity_seed: Some(seed),
            mobile: false,
            tier: BrowserTier::Stealth,
            profile_dir: None,
            proxy: None,
            visible: false,
        };
        let (_pooled, page) = pool.page(&opts).await.expect("open page");
        pool.navigate(&page, &site.url("/"))
            .await
            .expect("navigate");
        let out = page
            .evaluate(
                r#"(() => { const c = document.createElement('canvas'); c.width = 600; c.height = 200;
                const x = c.getContext('2d'); x.font = '22px Arial';
                for (let i = 0; i < 8; i++) x.fillText('Cwm fjordbank glyphs vext quiz ' + i, 3.3, 22.7 * (i + 1));
                return c.toDataURL(); })()"#,
            )
            .await
            .expect("evaluate");
        drawn.push(out.value().and_then(Value::as_str).unwrap().to_string());
        pool.close_page(page).await;
    }
    pool.shutdown().await;
    assert_ne!(drawn[0], drawn[1]);
}
