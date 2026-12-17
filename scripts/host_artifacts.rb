require "minitest/autorun"
require "open3"
require "yaml"

class HostArtifactsTest < Minitest::Test
  JOBS = YAML.safe_load(File.read(".github/workflows/ci.yml"), aliases: true).fetch("jobs")

  def dry_run(*args)
    output, status = Open3.capture2e("task", "--dry", "--verbose", *args)
    assert status.success?, output
    output
  end

  def test_one_dev_build_supplies_all_suites
    build = JOBS.fetch("host_build").fetch("steps")
    assert_includes build.map { |step| step["run"] }, "task host:test:artifacts"
    assert_includes build.map { |step| step["run"] }, "task host:build:tests"
    assert_includes build.to_s, "test -x target/playwright-driver/*/node"
    assert_includes build.to_s, "actions/upload-artifact@"
    assert_includes JOBS.dig("ci_success", "needs"), "host_build"
    %w[loco_unit loco_integration loco_browser].each do |name|
      suite = JOBS.fetch(name)
      assert_equal %w[changes host_build], suite.fetch("needs")
      assert_includes suite.fetch("steps").to_s, "actions/download-artifact@"
      refute_match(/rust-cache|cargo (build|test|run)/, suite.to_s)
    end
    commands = dry_run("host:build:tests")
    assert_match(/nextest list .*--cargo-profile dev --lib --test "\*" .*binaries-only/, commands)
    assert_includes commands, "--profile dev --example api-fixtures"
    assert_includes commands, "--profile dev --doc"
  end

  def test_exact_inputs_can_reuse_only_the_suite_archives
    steps = JOBS.fetch("host_build").fetch("steps")
    restore = steps.find { |step| step["id"] == "restore_host_archives" }
    assert_match(%r{actions/cache/restore@}, restore.fetch("uses"))
    refute restore.fetch("with").key?("restore-keys")
    assert_includes restore.dig("with", "key"), "steps.host_archive_key.outputs.key"
    assert_equal %w[loco_unit.tar.zst loco_integration.tar.zst loco_browser.tar.zst host-archives.sha256].sort,
                 restore.dig("with", "path").split.sort
    build = steps.find { |step| step["run"] == "task host:build:tests" }
    assert_equal "steps.reuse_host_archives.outputs.hit != 'true'", build.fetch("if")
    assert_equal build.fetch("if"), steps.find { |step| step["id"] == "pack" }.fetch("if")
    assert_equal 3, steps.count { |step| step["uses"]&.include?("actions/upload-artifact@") && !step.key?("if") }
  end

  def test_consumers_run_prebuilt_executables
    runs = dry_run("host:test:unit:prebuilt", "host:test:integration:prebuilt",
                   "host:test:canary", "host:test:browser:prebuilt", "PREBUILT=1")
    refute_match(/cargo (build|test|run)\b/, runs)
    assert_equal 5, runs.scan("nextest run --cargo-metadata target/cargo.json --binaries-metadata target/binaries.json").size
    assert_equal 5, runs.scan("--no-tests=fail").size
    assert_match(/competing_processes_prepare_once.*--run-ignored only/, runs)
    assert_match(/binary\(=browser\).*--run-ignored only/, runs)
    assert_match(/--run-ignored only .*canary::acceptance/, runs)
    assert_match(/kind\(lib\)/, runs)
    assert_match(/--profile api .*kind\(test\)/, runs)
    assert_includes runs, "canary::acceptance"
    assert_includes runs, "binary(=browser)"
    assert_includes runs, "target/debug/examples/api-fixtures cleanup"
    assert_match(%r{MEDTRACKER_PREBUILT.*exec target/debug/examples/api-fixtures prepare}, File.read(".config/nextest.toml"))
  end

  def test_isolated_partitions
    %w[integration browser].each do |suite|
      job = JOBS.fetch("loco_#{suite}")
      assert_equal [1, 2], job.dig("strategy", "matrix", "partition")
      assert_includes job.fetch("steps").to_s, "PARTITION=${{ matrix.partition }}"
      [1, 2].each do |part|
        commands = dry_run("host:test:#{suite}:prebuilt", "PARTITION=#{part}")
        assert_includes commands, "--partition hash:#{part}/2"
        next unless suite == "integration"

        assert_equal part == 1, commands.include?("competing_processes_prepare_once")
        assert_includes commands, "api-fixtures cleanup"
      end
    end
    browser = JOBS.dig("loco_browser", "steps").to_s
    assert_includes browser, "task host:test:canary PREBUILT=1"
    assert_includes browser, "browser-journey-screenshots-${{ matrix.partition }}"
  end

  def test_each_archive_contains_only_required_executables
    metadata = <<~JSON
      {"rust-binaries":{
        "med-tracker":{"kind":"lib","binary-path":"#{Dir.pwd}/target/lib"},
        "migration":{"kind":"lib","binary-path":"#{Dir.pwd}/target/migration"},
        "med-tracker::browser":{"kind":"test","binary-path":"#{Dir.pwd}/target/browser"},
        "med-tracker::care_api":{"kind":"test","binary-path":"#{Dir.pwd}/target/api"}
      }}
    JSON
    {
      "loco_unit" => %w[lib migration],
      "loco_browser" => %w[lib browser debug/med-tracker playwright-driver],
      "loco_integration" => %w[api browser debug/med-tracker debug/examples/api-fixtures]
    }.each do |job, files|
      output, status = Open3.capture2e("jq", "-er", "--arg", "job", job, "-f", "scripts/host_test_files.jq", stdin_data: metadata)
      assert status.success?, output
      assert_equal files.map { |file| "target/#{file}" }.sort, output.lines.map(&:chomp).sort
    end
  end
end
