use std::process::Command;

const BUILD: &str = include_str!("../.github/workflows/loco-images.yml");
const RELEASE: &str = include_str!("../.github/workflows/release-please.yml");
const PUBLISH: &str = "Publish tested images and assemble their manifest";
const BETA: &str = "Promote current main beta";

fn check(step: &str, setup: &str, success: bool, assertions: &str) {
    let workflow = if step == PUBLISH || step == BETA {
        BUILD
    } else {
        RELEASE
    };
    let script = workflow
        .split_once(&format!("- name: {step}\n"))
        .unwrap()
        .1
        .split_once("        run: |\n")
        .unwrap()
        .1
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with("          "))
        .map(|line| line.trim_start())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!script.is_empty());
    let expected = if success { "==" } else { "!=" };
    let run = format!(
        "{FIXTURE}
{setup}
set +e
(set -e
{script}
)
exit_code=$?
set -e
(( exit_code {expected} 0 ))
{assertions}"
    );
    let result = Command::new("bash")
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/opt/homebrew/bin:/sbin")
        .args(["-euo", "pipefail", "-c", &run])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{setup}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn publishes_only_verified_platform_digests() {
    check(
        PUBLISH,
        "",
        true,
        r#"
test "$(grep -c '^image push ' calls)" = 2
grep -Fx "buildx imagetools create --tag $IMAGE:sha-$REVISION $IMAGE@$amd $IMAGE@$arm" calls
grep -Fx "buildx imagetools create --tag $IMAGE:$RELEASE_VERSION $IMAGE@$DIGEST" calls
grep -Fx "digest=$DIGEST" outputs
grep -F "$IMAGE@$DIGEST" summary
test "$(grep -Ec ':latest|^build ' calls)" = 0
"#,
    );
}

#[test]
fn retries_only_the_missing_alias() {
    check(
        PUBLISH,
        "reject=yes",
        false,
        "test -f sha-$REVISION; test ! -f $RELEASE_VERSION",
    );
    check(
        PUBLISH,
        "cp index sha-$REVISION",
        true,
        r#"test "$(cat calls)" = "buildx imagetools create --tag $IMAGE:$RELEASE_VERSION $IMAGE@$DIGEST""#,
    );
    check(
        PUBLISH,
        "RELEASE_VERSION=",
        true,
        "test \"$(grep -c 'imagetools create' calls)\" = 1",
    );
    check(
        PUBLISH,
        "cp index sha-$REVISION; RELEASE_VERSION=",
        true,
        r#"test ! -s calls; grep -Fx "digest=$DIGEST" outputs"#,
    );
}

#[test]
fn rejects_unverified_images_and_aliases() {
    for setup in [
        "response=503",
        "response=404; body=html",
        "response=200; body='{\"schemaVersion\":2,\"config\":{}}'",
        "cp index sha-$REVISION; header=$amd",
        "cp index sha-$REVISION; cat index > $RELEASE_VERSION; echo >> $RELEASE_VERSION",
        "echo bad >> checked/checked-loco-amd64/image.tar.gz",
    ] {
        check(PUBLISH, setup, false, "test ! -s calls; test ! -s outputs");
    }
    check(
        PUBLISH,
        "wrong_arch=yes",
        false,
        "test \"$(grep -Ec 'push|create' calls)\" = 0",
    );
    check(PUBLISH, "wrong_alias=yes", false, "test ! -s outputs");
}

#[test]
fn promotes_only_current_main_and_checks_digest() {
    check(
        BETA,
        "",
        true,
        r#"
test "$(wc -l < calls)" -eq 2
grep -Fx "buildx imagetools create --tag $IMAGE:beta $IMAGE@$DIGEST" calls
grep -F 'Beta updated' summary"#,
    );
    check(
        BETA,
        "main=$(printf '%040d' 2)",
        true,
        "test ! -s calls; grep -F 'Beta unchanged' summary",
    );
    for setup in ["main=invalid", "lookup_fails=yes"] {
        check(BETA, setup, false, "test ! -s calls");
    }
    check(BETA, "registry=$amd", false, "test ! -s summary");
}

const FIXTURE: &str = r#"
RUNNER_TEMP=$(mktemp -d)
trap 'rm -rf "$RUNNER_TEMP"' EXIT
cd "$RUNNER_TEMP"
GITHUB_OUTPUT=outputs GITHUB_STEP_SUMMARY=summary GHCR_TOKEN=dummy GITHUB_ACTOR=fixture
GITHUB_REPOSITORY=example/fixture GH_REPO=example/fixture IMAGE=ghcr.io/example/fixture
RELEASE_TAG=v1.0.0 RELEASE_VERSION=1.0.0-rc.1 REVISION=$(printf '%040d' 1) main=$REVISION
amd=sha256:$(printf '%064d' 1) arm=sha256:$(printf '%064d' 2)
if [[ $OSTYPE == darwin* ]]; then sha256sum() { shasum -a 256 "$@"; }; fi
for platform in amd64 arm64; do
  dir=checked/checked-loco-$platform
  mkdir -p "$dir"
  (cd "$dir"; echo "$platform" > image.tar.gz; echo "sha256:$platform" > image.id; sha256sum image.id image.tar.gz > SHA256SUMS)
done
echo '{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[{"platform":{"os":"linux","architecture":"amd64"}},{"platform":{"os":"linux","architecture":"arm64"}}]}' > index
digest_of() { sha256sum "$1" | awk '{print "sha256:" $1}'; }
DIGEST=$(digest_of index)
missing='{"errors":[{"code":"MANIFEST_UNKNOWN"}]}'
touch calls
gh() { if [[ $1 == release ]]; then echo "$GH_REPO $*" > calls; return; fi; test -z "${lookup_fails:-}" || return 1; echo "$main"; }
curl() {
  local url="${!#}" file
  if [[ $url == */token ]]; then echo '{"token":"fixture"}'; return; fi
  file="${url##*/}"
  if [[ -f $file ]]; then
    cp "$file" "$manifest"
    echo "docker-content-digest: ${header:-$(digest_of "$manifest")}" > "$headers"
    echo 200
  else
    echo "${body:-$missing}" > "$manifest"
    echo "${response:-404}"
  fi
}
docker() {
  echo "$*" >> calls
  case "$*" in
    "image load "*) arch=$(cat "$4");;
    "image inspect "*.Id*) echo "sha256:$arch";;
    "image inspect "*.Os*) echo linux;;
    "image inspect "*) echo "${wrong_arch:-$arch}";;
    "image tag "*|"image push "*) ;;
    "buildx imagetools inspect "*-amd64*) echo "$amd";;
    "buildx imagetools inspect "*-arm64*) echo "$arm";;
    "buildx imagetools inspect "*) echo "${registry:-$DIGEST}";;
    "buildx imagetools create "*)
      local tag="${5##*:}"
      if [[ $tag == "$RELEASE_VERSION" && -n ${reject:-} ]]; then return 1; fi
      cp index "$tag"
      if [[ $tag == "$RELEASE_VERSION" && -n ${wrong_alias:-} ]]; then echo >> "$tag"; fi;;
    *) return 1;;
  esac
}
"#;

#[test]
fn release_uses_the_checked_repository_and_commit() {
    assert!(RELEASE.contains("needs: [release-please, docker]"));
    assert!(RELEASE.contains("GH_REPO: ${{ github.repository }}"));
    assert!(RELEASE.contains("uses: ./.github/workflows/loco-images.yml"));
    assert!(
        RELEASE.contains(
            "tag_name: ${{ needs.release-please.outputs.tag_name }}\n      publish: true"
        )
    );
    check(
        "Publish the release after image verification",
        "",
        true,
        r#"test "$(cat calls)" = "example/fixture release edit v1.0.0 --draft=false --verify-tag""#,
    );
    assert_eq!(
        BUILD.matches("uses: actions/checkout@").count(),
        BUILD
            .matches("ref: ${{ inputs.tag_name || github.sha }}")
            .count()
    );
    let publish = BUILD.split_once("\n  publish:\n").unwrap().1;
    assert!(!publish.contains("actions/checkout@"));
    assert!(!publish.contains(":latest"));
    assert!(!publish.contains("docker build "));
    for guard in [
        "needs: [image_amd64, image_arm64, scheduler_acceptance]",
        "needs: [checked_images, tooling]",
        "group: loco-image-publish-${{ github.sha }}\n      cancel-in-progress: false\n      queue: max",
        "if: github.repository == 'damacus/med-tracker' && github.ref == 'refs/heads/main' && ((github.event_name == 'push' && inputs.publish && inputs.tag_name != '') || (github.event_name == 'workflow_dispatch' && (inputs.publish || inputs.beta)))",
        "if: github.event_name == 'workflow_dispatch' && inputs.beta",
        "DIGEST: ${{ needs.publish.outputs.digest }}",
        "cancel-in-progress: ${{ github.event_name == 'pull_request' || (github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' && inputs.beta) }}",
    ] {
        assert!(BUILD.contains(guard), "{guard}");
    }
}

#[test]
fn deployment_defaults_match_the_release() {
    let output = Command::new("jq")
        .args(["-er", r#".["."]"#, ".release-please-manifest.json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let version = String::from_utf8(output.stdout).unwrap();
    let version = version.trim();
    assert!(BUILD.contains("IMAGE: ghcr.io/${{ github.repository }}"));
    let image = format!("ghcr.io/damacus/med-tracker:{version}");
    assert_eq!(
        include_str!("../compose.production.yaml")
            .matches(&format!("image: ${{LOCO_IMAGE:-{image}}}"))
            .count(),
        3
    );
    let helm = include_str!("../deploy/helm/values.yaml");
    assert!(helm.contains("repository: ghcr.io/damacus/med-tracker\n"));
    assert!(helm.contains(&format!("tag: {version} ")));
    let rust_package = r#".packages["."] | .["release-type"] == "rust" and .prerelease == false and (has("release-as") or has("version-file") | not)"#;
    let config = Command::new("jq")
        .args(["-e", rust_package, "release-please-config.json"])
        .output()
        .unwrap();
    assert!(config.status.success());
}

#[test]
fn both_native_builds_gate_publication() {
    let job = |name| {
        BUILD
            .split_once(&format!("\n  {name}:\n"))
            .unwrap()
            .1
            .split("\n\n  ")
            .next()
            .unwrap()
    };
    let amd = job("image_amd64");
    let arm = job("image_arm64");
    for (section, arch, suffix) in [(amd, "amd64", ""), (arm, "arm64", "-arm")] {
        assert!(section.contains("needs: tooling"));
        assert!(section.contains(&format!("ARCH: {arch}")));
        assert!(section.contains(&format!("name: Docker build ({arch})")));
        assert!(!section.contains("\n    if:"));
        let runner = section
            .split_once("runs-on: ubuntu-")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap();
        assert_eq!(runner.ends_with("-arm"), !suffix.is_empty());
    }
    assert!(amd.contains("steps: &image_steps") && arm.contains("steps: *image_steps"));
    assert_eq!(amd.matches("uses: docker/build-push-action@").count(), 1);
    assert!(amd.contains("run: task image:test\n"));
    assert!(amd.contains(r#"run: task image:test:upgrade PREVIOUS_IMAGE="$PREVIOUS_IMAGE""#));
    let scheduler = job("scheduler_acceptance");
    assert!(scheduler.contains("needs: image_amd64"));
    assert!(scheduler.contains("run: task test:scheduler:image"));
    assert!(
        amd.find("&classic_image_store").unwrap()
            < amd.find("docker/setup-buildx-action@").unwrap()
    );
    assert!(amd.contains("containerd-snapshotter") && amd.contains(" = false"));
    for consumer in [scheduler, job("checked_images"), job("publish")] {
        assert!(consumer.contains("*classic_image_store"));
    }
}
