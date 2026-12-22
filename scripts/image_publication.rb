require "json"
require "minitest/autorun"
require "open3"
require "tmpdir"
require "yaml"

class ImagePublicationTest < Minitest::Test
  WORKFLOW = YAML.safe_load(File.read(".github/workflows/loco-images.yml"), aliases: true)
  JOBS = WORKFLOW.fetch("jobs")
  RELEASE = YAML.safe_load(File.read(".github/workflows/release-please.yml"), aliases: true).fetch("jobs")
  PUBLISH = JOBS.fetch("publish").fetch("steps").find { |step| step["id"] == "publish" }
  BETA = JOBS.fetch("beta").fetch("steps").last
  IMAGE = "ghcr.io/example/fixture"
  SHA = "sha-#{'1'.rjust(40, '0')}"
  VERSION = "1.0.0-rc.1"

  def test_publishes_verified_digests
    simulate
    assert_equal 2, @calls.grep(/^image push /).size
    sources = [1, 2].map { |n| "#{IMAGE}@sha256:#{n.to_s.rjust(64, '0')}" }
    assert_equal ["buildx imagetools create --tag #{IMAGE}:#{SHA} #{sources.join(' ')}", alias_command], @creates
    refute_match(/:latest|^build /, @calls.join("\n"))
    assert_includes @summary, "#{IMAGE}@#{@digest}"
    assert_equal "digest=#{@digest}\n", @outputs
  end

  def test_retry_never_replaces_verified_sha
    simulate("reject=yes", success: false)
    assert @canonical
    refute @alias
    simulate("cp index sha-$REVISION")
    assert_equal [alias_command], @calls
    simulate("RELEASE_VERSION=")
    assert_equal 1, @creates.size
    simulate("cp index sha-$REVISION; RELEASE_VERSION=")
    assert_empty @calls
    assert_equal "digest=#{@digest}\n", @outputs
  end

  def test_rejects_unverified_images_and_aliases
    ["response=503", "response=404; body=html", %q(response=200; body='{"schemaVersion":2,"config":{}}'),
     "cp index sha-$REVISION; header=$amd",
     "cp index sha-$REVISION; cat index > $RELEASE_VERSION; echo >> $RELEASE_VERSION",
     "echo bad >> checked/checked-loco-amd64/image.tar.gz"].each do |setup|
      simulate(setup, success: false)
      assert_empty @calls
      assert_empty @outputs
    end
    simulate("wrong_arch=yes", success: false)
    assert_empty @calls.grep(/push|create/)
    simulate("wrong_alias=yes", success: false)
    assert_empty @outputs
  end

  def test_beta_requires_current_main_and_verified_digest
    simulate(step: BETA)
    assert_equal 2, @calls.size
    assert_equal "buildx imagetools create --tag #{IMAGE}:beta #{IMAGE}@#{@digest}", @calls.first
    assert_includes @summary, "Beta updated"
    simulate("main=$(printf '%040d' 2)", step: BETA)
    assert_empty @calls
    assert_includes @summary, "Beta unchanged"
    %w[main=invalid lookup_fails=yes].each do |setup|
      simulate(setup, step: BETA, success: false)
      assert_empty @calls
    end
    simulate("registry=$amd", step: BETA, success: false)
    assert_empty @summary
  end

  def test_release_uses_checked_repository_and_commit
    assert_equal %w[release-please docker], RELEASE.dig("publish-release", "needs")
    assert_equal "./.github/workflows/loco-images.yml", RELEASE.dig("docker", "uses")
    assert_equal({"tag_name" => "${{ needs.release-please.outputs.tag_name }}", "publish" => true}, RELEASE.dig("docker", "with"))
    release = RELEASE.dig("publish-release", "steps").last
    assert_equal "${{ github.repository }}", release.dig("env", "GH_REPO")
    simulate(step: release)
    assert_equal ["example/fixture release edit v1.0.0 --draft=false --verify-tag"], @calls
    JOBS.each do |name, job|
      job.fetch("steps").each do |step|
        next unless step["uses"].to_s.start_with?("actions/checkout@")
        refute_includes %w[publish beta], name
        assert_equal "${{ inputs.tag_name || github.sha }}", step.dig("with", "ref")
      end
    end
    refute_match(/:latest|docker build /, PUBLISH.fetch("run"))
    assert_equal %w[image_amd64 image_arm64 scheduler_acceptance], JOBS.dig("checked_images", "needs")
    assert_equal %w[checked_images tooling], JOBS.dig("publish", "needs")
    assert_equal "publish", JOBS.dig("beta", "needs")
    assert_equal "github.event_name == 'workflow_dispatch' && inputs.beta", JOBS.dig("beta", "if")
    assert_equal "${{ needs.publish.outputs.digest }}", BETA.dig("env", "DIGEST")
    assert_equal "github.repository == 'damacus/med-tracker' && github.ref == 'refs/heads/main' && " \
                 "((github.event_name == 'push' && inputs.publish && inputs.tag_name != '') || " \
                 "(github.event_name == 'workflow_dispatch' && (inputs.publish || inputs.beta)))", JOBS.dig("publish", "if")
    assert_equal({"group" => "loco-image-publish-${{ github.sha }}", "cancel-in-progress" => false, "queue" => "max"},
                 JOBS.dig("publish", "concurrency"))
    assert_equal "${{ github.event_name == 'pull_request' || (github.event_name == 'workflow_dispatch' && " \
                 "github.ref == 'refs/heads/main' && inputs.beta) }}", WORKFLOW.dig("concurrency", "cancel-in-progress")
  end

  def test_deployment_defaults_match_release
    package = JSON.parse(File.read("release-please-config.json")).dig("packages", ".")
    assert_equal "rust", package["release-type"]
    assert_equal false, package["prerelease"]
    refute package.key?("release-as")
    refute package.key?("version-file")
    version = JSON.parse(File.read(".release-please-manifest.json")).fetch(".")
    assert_equal "ghcr.io/${{ github.repository }}", PUBLISH.dig("env", "IMAGE")
    image = "ghcr.io/damacus/med-tracker"
    defaults = File.read("compose.production.yaml").scan(/image: \$\{LOCO_IMAGE:-([^}]+)\}/).flatten
    assert_equal ["#{image}:#{version}"] * 3, defaults
    helm = YAML.safe_load(File.read("deploy/helm/values.yaml"), aliases: true).dig("controllers", "web", "containers", "app", "image")
    assert_equal image, helm.fetch("repository")
    assert_equal version, helm.fetch("tag").to_s
  end

  def test_native_builds_gate_publication
    steps = JOBS.dig("image_amd64", "steps")
    {"amd64" => "", "arm64" => "-arm"}.each do |arch, suffix|
      job = JOBS.fetch("image_#{arch}")
      assert_equal "tooling", job["needs"]
      assert_equal arch, job.dig("env", "ARCH")
      assert_equal "Docker build (#{arch})", job["name"]
      assert_match(/\Aubuntu-\d+\.\d+#{suffix}\z/, job["runs-on"])
      assert_equal "github.event_name != 'push' || inputs.tag_name != ''", job["if"]
      assert_equal steps, job["steps"]
    end
    assert_equal 1, steps.count { |s| s["uses"].to_s.start_with?("docker/build-push-action@") }
    assert_includes steps.map { |s| s["run"] }, "task image:test"
    assert_includes steps.map { |s| s["run"] }, 'task image:test:upgrade PREVIOUS_IMAGE="$PREVIOUS_IMAGE"'
    assert_equal "image_amd64", JOBS.dig("scheduler_acceptance", "needs")
    assert JOBS.dig("scheduler_acceptance", "steps").any? { |s| s["run"] == "task test:scheduler:image" }
    store = steps.find { |s| s["run"].to_s.match?(/containerd-snapshotter.* = false/) }
    assert_operator steps.index(store), :<, steps.index { |s| s["uses"].to_s.start_with?("docker/setup-buildx-action@") }
    %w[scheduler_acceptance checked_images publish].each { |name| assert_includes JOBS.dig(name, "steps"), store }
  end

  private

  def alias_command
    "buildx imagetools create --tag #{IMAGE}:#{VERSION} #{IMAGE}@#{@digest}"
  end

  def simulate(setup = "", step: PUBLISH, success: true)
    Dir.mktmpdir do |dir|
      env = {"PATH" => "/usr/bin:/bin:/opt/homebrew/bin:/sbin", "RUNNER_TEMP" => dir}
      script = [FIXTURE, setup, step.fetch("run")].join("\n")
      _, error, status = Open3.capture3(env, "bash", "-euo", "pipefail", "-c", script, chdir: dir, unsetenv_others: true)
      assert_equal success, status.success?, "#{setup}: #{error}"
      read = ->(file) { File.read(File.join(dir, file)) if File.exist?(File.join(dir, file)) }
      @calls = read.call("calls").lines.map(&:chomp)
      @creates = @calls.grep(/^buildx imagetools create /)
      @digest = read.call("digest").strip
      @summary = read.call("summary").to_s
      @outputs = read.call("outputs").to_s
      @canonical = read.call(SHA)
      @alias = read.call(VERSION)
    end
  end

  FIXTURE = <<~'BASH'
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
    echo "$DIGEST" > digest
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
  BASH
end
