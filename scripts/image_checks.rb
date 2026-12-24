require "json"
require "minitest/autorun"
require "open3"
require "yaml"

class ImageChecksTest < Minitest::Test
  SOURCE = File.read(".github/workflows/loco-images.yml")
  WORKFLOW = YAML.safe_load(SOURCE, aliases: true)
  BUILD = WORKFLOW.dig("jobs", "image_amd64", "steps")
  DOCKER = File.read("Dockerfile")
  CARGO = File.read("Cargo.toml")

  def step(id, env)
    steps = BUILD + WORKFLOW.dig("jobs", "tooling", "steps")
    script = steps.find { |s| s["id"] == id }.fetch("run")
    mock = 'gh() { echo "$RELEASES"; }'
    output, _, status = Open3.capture3(env.merge("GITHUB_OUTPUT" => "/dev/stdout"),
                                      "bash", "-eo", "pipefail", "-c", "#{mock}\n#{script}")
    output.strip if status.success?
  end

  def test_cache_summary_distinguishes_reuse_from_transfer_errors
    summary = BUILD.find { |s| s["id"] == "cache_summary" }.fetch("run")
    commands = <<~'SH'
      docker() {
        case "$*" in
          *"history inspect"*) echo '{"NumCachedSteps":6,"NumTotalSteps":10}' ;;
          *"history logs"*) echo '#30 88.1 Finished `release` profile [optimized] target(s) in 1m 28s' ;;
          *) return 1 ;;
        esac
      }
    SH
    env = {"GITHUB_STEP_SUMMARY" => "/dev/stdout", "ARCH" => "amd64", "RESULT" => "success",
           "RESTORE_START" => "100", "BUILD_START" => "108", "BUILDER" => "fixture"}
    [["true", "success", "exact"], ["false", "success", "fallback"],
     ["", "skipped", "miss"], ["true", "failure", "transfer failed"]].each do |exact, outcome, expected|
      output, status = Open3.capture2e(env.merge("EXACT" => exact, "MOUNTS" => outcome),
                                     "bash", "-eo", "pipefail", "-c", commands + summary)
      assert status.success?, output
      assert_includes output, "Cargo mounts: #{expected}, restore and transfer 8s"
      assert_includes output, "BuildKit: 6/10 steps cached (60%)"
      assert_includes output, "Cargo release build: 1m 28s"
    end
  end

  def test_release_requires_checked_commit_and_cargo_version
    head = %x(git rev-parse HEAD).strip
    version = CARGO[/^version = "([^"]+)"/, 1]
    check = ->(sha, tag) { step("release", "RELEASE_REVISION" => sha, "RELEASE_TAG" => tag) }
    assert_equal "release_version=", check.call(head, "")
    assert_equal "release_version=#{version}", check.call(head, "v#{version}")
    assert_nil check.call("invalid", "")
    ["v0.0.0", "v1.0.0+build", "v1.0.0\n", "main"].each { |tag| assert_nil check.call(head, tag) }
  end

  def test_previous_stable_release_in_numeric_order
    releases = [{tagName: "v0.6.12", isDraft: true}, {tagName: "v0.6.11", isPrerelease: true},
                {tagName: "v0.6.10"}, {tagName: "v0.6.8"}, {tagName: "v0.6.14\n"}]
    check = ->(tag) { step("upgrade", "RELEASE_TAG" => tag, "RELEASES" => releases.to_json) }
    assert_equal "image=ghcr.io/damacus/med-tracker:0.6.10", check.call("")
    assert_equal "image=ghcr.io/damacus/med-tracker-loco:0.6.8", check.call("v0.6.10-rc.1")
    assert_nil check.call("v0.6.8")
  end

  def test_native_triggers_and_cache_scope
    paths = (WORKFLOW["on"] || WORKFLOW[true]).dig("pull_request", "paths")
    %w[Dockerfile Cargo.lock migration/** config/production.yaml scripts/image*.rb scripts/image.mql.yaml].each do |path|
      assert_includes paths, path
    end
    assert_empty paths.grep(%r{^(Taskfile|src/\*\*$|src/models/platform/\*\*|assets/\*\*|deploy/helm|compose.production)})
    assert_includes SOURCE, "hashFiles('Dockerfile')"
    assert_includes SOURCE, "hashFiles('Cargo.lock')"
    restore = BUILD.find { |s| s["id"] == "cargo_restore" }
    assert_match %r{^actions/cache/restore@}, restore["uses"]
    assert_includes restore.dig("with", "key"), "env.ARCH"
    refute BUILD.any? { |s| s["uses"]&.match?(%r{^actions/cache@}) }
    mounts = JSON.parse(BUILD.find { |s| s["id"] == "cargo_mounts" }.dig("with", "cache-map"))
    %w[registry git target].each do |name|
      path = name == "target" ? "/app/target" : "/usr/local/cargo/#{name}"
      assert_includes DOCKER, "id=loco-#{name}-${TARGETARCH},target=#{path},sharing=locked"
      assert_equal({"id" => "loco-#{name}-${{ env.ARCH }}", "target" => path, "sharing" => "locked"},
                   mounts.fetch("${{ runner.temp }}/loco-cargo-cache/#{name}"))
    end
    refute_includes SOURCE, ".mjs"
  end

  def test_only_main_warms_native_caches
    push = (WORKFLOW["on"] || WORKFLOW[true]).fetch("push")
    assert_equal ["main"], push["branches"]
    %w[Dockerfile Cargo.lock Cargo.toml migration/Cargo.toml package-lock.json .github/workflows/loco-images.yml].each do |path|
      assert_includes push.fetch("paths"), path
    end
    refute_includes push.fetch("paths"), "src/**"
    jobs = WORKFLOW.fetch("jobs")
    warm = jobs.fetch("warm_cache")
    assert_equal "github.repository == 'damacus/med-tracker' && github.event_name == 'push' && github.ref == 'refs/heads/main' && !inputs.tag_name && !inputs.publish", warm["if"]
    assert_equal "write", warm.dig("permissions", "packages")
    assert_equal %w[amd64 arm64], warm.dig("strategy", "matrix", "include").map { |s| s.fetch("arch") }
    writer = warm.fetch("steps")
    assert_equal BUILD.find { |s| s["id"] == "cargo_restore" }.fetch("with"),
                 writer.find { |s| s["id"] == "cargo_restore" }.fetch("with")
    assert writer.any? { |s| s["uses"]&.start_with?("actions/cache@") }
    assert_equal BUILD.find { |s| s["id"] == "cargo_mounts" }, writer.find { |s| s["id"] == "cargo_mounts" }
    assert_equal "${{ github.job != 'warm_cache' }}",
                 writer.find { |s| s["id"] == "cargo_mounts" }.fetch("continue-on-error")
    refute_match(/upload-artifact|image push|imagetools create/, writer.to_s)
    %w[image_amd64 image_arm64].each do |name|
      assert_equal "read", jobs.dig(name, "permissions", "packages")
      assert_equal "github.event_name != 'push' || inputs.tag_name != ''", jobs.dig(name, "if")
    end
    [BUILD, writer].each do |steps|
      build = steps.find { |s| s["id"] == "image_build" }.fetch("with")
      assert_includes build.fetch("cache-from"), "type=registry,ref=ghcr.io/damacus/med-tracker-buildcache:"
      assert_includes build.fetch("cache-from"), "env.ARCH"
      assert_includes build.fetch("cache-to"), "github.job == 'warm_cache'"
      assert_includes build.fetch("cache-to"), "mode=max"
      refute build["push"]
      assert_includes steps.find { |s| s["id"] == "cache_summary" }.fetch("run"), "GITHUB_STEP_SUMMARY"
    end
  end

  def test_native_build_uses_runner_parallelism
    build = BUILD.find { |step| step["uses"].to_s.start_with?("docker/build-push-action@") }
    before_build = BUILD.take_while { |step| step != build }
    assert_includes before_build.last.fetch("run"), 'echo "CARGO_BUILD_JOBS=$(nproc)" >> "$GITHUB_ENV"'
    assert_includes build.dig("with", "build-args").lines.map(&:chomp), 'CARGO_BUILD_JOBS=${{ env.CARGO_BUILD_JOBS }}'
    assert_includes DOCKER, "ARG CARGO_BUILD_JOBS=2"
  end

  def test_docker_toolchains_match_ci
    rust_version = DOCKER[/^FROM rust:([\d.]+)/, 1]
    assert_equal "version=#{rust_version}", step("rust_version", {})
    setup = WORKFLOW.dig("jobs", "tooling", "steps").find { |s| s["uses"].to_s.start_with?("dtolnay/rust-toolchain@") }
    assert_equal "${{ steps.rust_version.outputs.version }}", setup.dig("with", "toolchain")
    rust = Gem::Version.new(rust_version)
    assert_equal rust.segments.first(2), %x(rustc --version).split[1].split(".").first(2).map(&:to_i)
    assert_operator rust, :>=, Gem::Version.new(CARGO[/^rust-version = "([^"]+)"/, 1])
    node = DOCKER[/^FROM node:(\d+)/, 1]
    assert_includes File.readlines("mise.toml", chomp: true), "node = \"#{node}\""
    ci = YAML.safe_load(File.read(".github/workflows/ci.yml"), aliases: true)
    steps = ci.fetch("jobs").values.flat_map { |job| job.fetch("steps", []) }
    assert_equal [node], steps.filter_map { |s| s.dig("with", "node-version")&.to_s }.uniq
    assert_equal ["stable"], steps.filter_map { |s| s.dig("with", "toolchain") }.uniq
    versions = lambda do |workflow|
      workflow.fetch("jobs").values.flat_map { |job| job.fetch("steps", []) }
              .filter_map { |s| s.dig("with", "version") if s["uses"].to_s.start_with?("arduino/setup-task@") }.uniq
    end
    refute_empty versions.call(ci)
    assert_equal versions.call(ci), versions.call(WORKFLOW)
  end

  def test_upgrade_requires_baseline_and_ignores_filters
    commands, status = Open3.capture2e("task", "--dry", "--verbose", "image:test:upgrade",
                                       "PREVIOUS_IMAGE=example", "FILTER=fixture")
    assert status.success?, commands
    assert_match(/ruby scripts\/image_runtime.rb$/, commands)
    assert_includes commands, 'test -n "$LOCO_PREVIOUS_IMAGE"'
  end
end
