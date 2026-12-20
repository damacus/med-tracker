use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use playwright_rs::protocol::{Page, Viewport};

use super::Journey;

#[derive(serde::Deserialize)]
struct Layout {
    width: u32,
    height: u32,
    boxes: Vec<[u32; 5]>,
}

async fn layout_capture(page: &Page, origin: &str) -> Option<Vec<u8>> {
    let layout = page
        .evaluate::<Option<Layout>>(include_str!("failure-layout.js"), origin)
        .await
        .ok()??;
    if !(1..=1920).contains(&layout.width) || !(1..=1440).contains(&layout.height) {
        return None;
    }
    let mut html = String::from("<!doctype html><body style='margin:0;overflow:hidden'>");
    for [role, x, y, width, height] in layout.boxes.into_iter().take(200) {
        if x.checked_add(width)? > layout.width || y.checked_add(height)? > layout.height {
            return None;
        }
        let colour = match role {
            0 => "#e1e6ea",
            1 => "#ffd394",
            2 => "#aad2ff",
            3 => "#9660db",
            _ => return None,
        };
        write!(html, "<div style='position:absolute;left:{x}px;top:{y}px;width:{width}px;height:{height}px;background:{colour}'></div>").ok()?;
    }
    let clean = page.context().ok()?.browser()?.new_page().await.ok()?;
    clean
        .set_viewport_size(Viewport {
            width: layout.width,
            height: layout.height,
        })
        .await
        .ok()?;
    clean.set_content(&html, None).await.ok()?;
    let png = clean.screenshot(None).await.ok()?;
    (png.len() <= 512 * 1024).then_some(png)
}

pub(super) async fn record(journey: &Journey, root: &Path, failure: &str) {
    if !root.is_absolute() || root.is_symlink() {
        return;
    }
    let Some(slot) = (0..8)
        .map(|n| root.join(format!("failure-{n}")))
        .find(|path| std::fs::create_dir(path).is_ok())
    else {
        return;
    };
    let capture = tokio::time::timeout(
        Duration::from_secs(3),
        layout_capture(&journey.page, &journey.origin),
    )
    .await;
    let layout = match capture {
        Ok(Some(bytes)) if std::fs::write(slot.join("layout.png"), &bytes).is_ok() => "saved",
        _ => "unavailable",
    };
    let current = std::thread::current();
    let name = current
        .name()
        .filter(|name| {
            name.len() <= 192
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b':')
        })
        .unwrap_or("unknown");
    let receipt = format!("test={name}\nfailure={failure}\nlayout={layout}\n");
    let _ = std::fs::write(slot.join("receipt.txt"), receipt);
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn failed_journey_preserves_original_panic_and_only_layout() {
    use super::{AssertUnwindSafe, FutureExt, Viewport};
    let directory = tempfile::tempdir().unwrap();
    let journey = super::Journey::start(
        Viewport {
            width: 390,
            height: 844,
        },
        None,
    )
    .await;
    journey
        .page
        .goto(&format!("{}/login?marker=private", journey.origin), None)
        .await
        .unwrap();
    let wrong_port = if journey.origin.ends_with(":44001") {
        44002
    } else {
        44001
    };
    assert!(
        layout_capture(&journey.page, &format!("http://localhost:{wrong_port}"))
            .await
            .is_none()
    );
    let result = AssertUnwindSafe(super::run_started_journey(
        journey,
        Some(directory.path()),
        Duration::from_secs(60),
        |journey| Box::pin(async move {
            journey.page.set_content(
                "<body style='background:red'><button style='position:fixed;left:0;top:0;width:150px;height:80px'>private</button><input type=password value=secret>",
                None
            ).await.unwrap();
            panic!("original synthetic assertion");
        })
    )).catch_unwind().await.unwrap_err();
    assert_eq!(
        result.downcast_ref::<&str>(),
        Some(&"original synthetic assertion")
    );
    let slot = directory.path().join("failure-0");
    let receipt = std::fs::read_to_string(slot.join("receipt.txt")).unwrap();
    assert!(receipt.contains("failure=panic\nlayout=saved"));
    assert!(!receipt.contains("private") && !receipt.contains("secret"));
    let png = image::open(slot.join("layout.png")).unwrap().into_rgb8();
    assert_eq!(png.dimensions(), (390, 844));
    assert_ne!(png.get_pixel(40, 40), png.get_pixel(300, 300));
    assert!(
        png.pixels()
            .all(|pixel| matches!(pixel.0, [255, 255, 255] | [170, 210, 255] | [255, 211, 148]))
    );
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn timed_out_journey_preserves_failure_when_page_is_unavailable() {
    use super::{AssertUnwindSafe, FutureExt, Viewport};
    let directory = tempfile::tempdir().unwrap();
    let journey = super::Journey::start(
        Viewport {
            width: 390,
            height: 844,
        },
        None,
    )
    .await;
    journey.page.close().await.unwrap();
    let result = AssertUnwindSafe(super::run_started_journey(
        journey,
        Some(directory.path()),
        Duration::from_millis(1),
        |_| Box::pin(std::future::pending()),
    ))
    .catch_unwind()
    .await
    .unwrap_err();
    assert!(
        result
            .downcast_ref::<String>()
            .unwrap()
            .contains("journey timed out")
    );
    let slot = directory.path().join("failure-0");
    let receipt = std::fs::read_to_string(slot.join("receipt.txt")).unwrap();
    assert!(receipt.contains("failure=timeout\nlayout=unavailable"));
    assert!(!slot.join("layout.png").exists());
}
