use std::{fs, io, path::Path};

use async_trait::async_trait;
use axum::{
    Extension, Router,
    extract::{Path as RoutePath, Request, State},
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use loco_rs::{
    Result,
    app::{AppContext, Initializer},
    controller::views::{ViewEngine, engines::TeraView},
    environment::Environment,
};
use sha2::{Digest, Sha256};
use tower_http::services::ServeDir;

const IMMUTABLE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const NO_STORE: HeaderValue = HeaderValue::from_static("no-store");

fn asset_version(root: &Path) -> io::Result<String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }

    files.sort_unstable();
    let mut digest = Sha256::new();
    for file in files {
        let name = file.strip_prefix(root).map_err(io::Error::other)?;
        let bytes = fs::read(&file)?;
        digest.update(name.as_os_str().as_encoded_bytes());
        digest.update([0]);
        digest.update(bytes.len().to_be_bytes());
        digest.update(bytes);
    }
    Ok(hex::encode(digest.finalize()))
}

async fn asset_cache(
    State(cacheable_version): State<Option<String>>,
    RoutePath(version): RoutePath<String>,
    request: Request,
    next: Next,
) -> Response {
    if version.len() != 64
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return (StatusCode::NOT_FOUND, [(CACHE_CONTROL, NO_STORE)]).into_response();
    }

    let mut response = next.run(request).await;
    let policy = if cacheable_version.as_deref() == Some(version.as_str())
        && matches!(
            response.status(),
            StatusCode::OK | StatusCode::PARTIAL_CONTENT | StatusCode::NOT_MODIFIED
        ) {
        IMMUTABLE
    } else {
        NO_STORE
    };
    response.headers_mut().insert(CACHE_CONTROL, policy);
    response
}

#[derive(Clone)]
struct AssetVersion(String);

pub(crate) fn mount_versioned_assets(router: Router, ctx: &AppContext) -> io::Result<Router> {
    let Some(assets) = ctx
        .config
        .server
        .middlewares
        .static_assets
        .as_ref()
        .filter(|assets| assets.enable && assets.folder.path.is_dir())
    else {
        return Ok(router);
    };
    let version = asset_version(&assets.folder.path)?;
    ctx.shared_store.insert(AssetVersion(version.clone()));
    let files = ServeDir::new(&assets.folder.path).append_index_html_on_directories(false);
    let files = if assets.precompressed {
        files.precompressed_gzip()
    } else {
        files
    };
    let cacheable_version =
        matches!(ctx.environment, Environment::Production | Environment::Test).then_some(version);
    let versioned = Router::new()
        .fallback_service(files)
        .layer(middleware::from_fn_with_state(
            cacheable_version,
            asset_cache,
        ));
    Ok(router.nest("/assets/{version}", versioned))
}

pub struct ViewEngineInitializer;

#[async_trait]
impl Initializer for ViewEngineInitializer {
    fn name(&self) -> String {
        "view-engine".to_string()
    }

    async fn after_routes(&self, router: Router, ctx: &AppContext) -> Result<Router> {
        let canary_enabled = crate::models::canary::enabled(ctx);
        let version = ctx
            .shared_store
            .get::<AssetVersion>()
            .map_or_else(String::new, |asset| asset.0);
        #[expect(
            clippy::result_large_err,
            reason = "Loco fixes this infallible callback to its framework error type"
        )]
        let view = TeraView::build_with_post_process(move |tera| {
            tera.global_context().insert("wordmark", crate::WORDMARK);
            tera.global_context()
                .insert("canary_enabled", &canary_enabled);
            tera.global_context().insert("asset_version", &version);
            Ok(())
        })?;
        Ok(router.layer(Extension(ViewEngine::from(view))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_version_changes_when_a_nested_asset_changes() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        let fonts = root.join("fonts");
        fs::create_dir(&fonts)?;
        let font = fonts.join("sample.woff2");
        fs::write(&font, b"original")?;
        let original = asset_version(root)?;
        assert_eq!(asset_version(root)?, original);
        fs::write(&font, b"modified")?;
        assert_ne!(asset_version(root)?, original);
        Ok(())
    }
}
