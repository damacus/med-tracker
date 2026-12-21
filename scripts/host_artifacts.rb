require "minitest/autorun"
require "open3"
require "tmpdir"
require "yaml"

class HostArtifactsTest < Minitest::Test
  JOBS = YAML.safe_load(File.read(".github/workflows/ci.yml"), aliases: true).fetch("jobs")

  def dry_run(*args)
    output, status = Open3.capture2e("task", "--dry", "--verbose", *args)
    assert status.success?, output
    output
  end

  def test_only_main_host_build_saves_the_shared_dependency_cache
    scheduler = YAML.safe_load(File.read(".github/workflows/loco-images.yml"), aliases: true).dig("jobs", "scheduler_acceptance")
    [JOBS.fetch("loco_lint"), scheduler, JOBS.fetch("host_build")].each do |job|
      cache = job.fetch("steps").find { |s| s.dig("with", "shared-key") == "loco-tests-v1" }
      writer = job == JOBS.fetch("host_build")
      assert_equal(writer ? "${{ github.event_name == 'push' && github.ref == 'refs/heads/main' }}" : "false",
                   cache.dig("with", "save-if"))
    end
  end

  def test_one_dev_build_supplies_all_suites
    build = JOBS.fetch("host_build").fetch("steps")
    assert_includes build.map { |step| step["run"] }, "task host:test:artifacts"
    assert_includes build.map { |step| step["run"] }, "task host:build:tests"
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

  def test_browser_driver_must_be_one_complete_executable_pair
    steps = JOBS.dig("host_build", "steps")
    verify = steps.find { |step| step["id"] == "verify_driver" }
    refute_nil verify
    refute verify.key?("if")
    assert_operator steps.index(verify), :<, steps.index { |step| step["id"] == "pack" }
    check = verify.fetch("run")
    browser = JOBS.dig("loco_browser", "steps")
    index = browser.index { |step| step["run"] == check }
    assert_operator index, :>, browser.index { |step| step["name"] == "Verify and restore host tests" }
    Dir.mktmpdir do |dir|
      dir = File.realpath(dir)
      root = File.join(dir, "target/playwright-driver")
      driver = File.join(root, "playwright-1.65.2-linux-node26.13.1")
      node = File.join(driver, "node")
      cli = File.join(driver, "package/cli.js")
      env = {"GITHUB_ENV" => File.join(dir, "env")}
      run = -> { Open3.capture2e(env, "bash", "-ec", check, chdir: dir) }
      refute run.call.last.success?, "Missing driver"
      FileUtils.mkdir_p(File.dirname(cli))
      File.write(node, "node")
      File.chmod(0o755, node)
      FileUtils.mkdir_p(File.join(root, "old/package"))
      File.write(File.join(root, "old/package/cli.js"), "old")
      output, status = run.call
      refute status.success?, "A stale CLI must not complete the new driver"
      assert_includes output, "Playwright"
      FileUtils.remove_entry(File.join(root, "old"))
      refute run.call.last.success?, "Missing CLI"
      File.write(cli, "cli")
      File.chmod(0o644, node)
      refute run.call.last.success?, "Non-executable Node"
      File.chmod(0o755, node)
      output, status = run.call
      assert status.success?, output
      assert_includes File.readlines(env.fetch("GITHUB_ENV"), chomp: true), "PLAYWRIGHT_DRIVER_PATH=#{driver}"
      env["PLAYWRIGHT_NODE_EXE"] = "other"
      refute run.call.last.success?
      env.delete("PLAYWRIGHT_NODE_EXE")
      FileUtils.cp_r(driver, File.join(root, "old"))
      refute run.call.last.success?, "Multiple driver versions"
      FileUtils.remove_entry(driver)
      refute run.call.last.success?, "Stale version"
      FileUtils.mv(File.join(root, "old"), File.join(dir, "old"))
      File.symlink(File.join(dir, "old"), driver)
      refute run.call.last.success?, "Symlink"
    end
  end

  def test_warm_rust_cache_cannot_supply_the_browser_driver
    steps = JOBS.dig("host_build", "steps")
    prepare = steps.find { |step| step["id"] == "prepare_driver" }
    refute_nil prepare
    refute prepare.key?("if")
    assert_operator steps.index(prepare), :>, steps.index { |step| step["uses"]&.include?("rust-cache@") }
    assert_operator steps.index(prepare), :<, steps.index { |step| step["run"] == "task host:build:tests" }
    Dir.mktmpdir do |dir|
      root = File.join(dir, "target/playwright-driver")
      env = {"PLAYWRIGHT_DRIVER_CACHE_DIR" => root, "RUNNER_TEMP" => dir}
      stub = "cargo() { echo 'Restored target lacks CACHEDIR.TAG'; return 101; }\n"
      FileUtils.mkdir_p(File.join(dir, "target/debug"))
      [false, true].each do |warm|
        FileUtils.mkdir_p(File.join(root, "stale")) if warm
        output, status = Open3.capture2e(env, "bash", "-ec", stub + prepare.fetch("run"), chdir: dir)
        assert status.success?, output
        assert File.directory?(File.join(dir, "target/debug"))
        refute File.exist?(root)
      end
    end
  end

  def test_archives_are_transferred_once_and_verified_by_consumers
    steps = JOBS.fetch("host_build").fetch("steps")
    refute steps.any? { |step| step["uses"]&.start_with?("actions/cache") }
    assert steps.any? { |step| step["uses"]&.start_with?("Swatinem/rust-cache@") }
    uploads = steps.select { |step| step["uses"]&.start_with?("actions/upload-artifact@") }
    assert_equal %w[loco_unit loco_integration loco_browser], uploads.map { |s| s["id"] }
    uploads.each do |step|
      refute step.key?("if")
      assert_equal 1, step.dig("with", "retention-days")
      name = step.fetch("id")
      assert_includes JOBS.dig("host_build", "outputs").fetch("#{name}_sha"), "archive_digests"
      assert_includes JOBS.fetch(name).to_s, "sha256sum"
    end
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
