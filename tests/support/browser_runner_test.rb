require "minitest/autorun"
require "open3"
require "tmpdir"
require "yaml"

class BrowserRunnerTest < Minitest::Test
  STEPS = YAML.safe_load(File.read(".github/workflows/ci.yml"), aliases: true)
              .fetch("jobs").fetch("loco_browser").fetch("steps")

  def test_browser_task_preserves_full_output_status_and_only_a_safe_receipt
    step = STEPS.find { |s| s["run"]&.include?("task host:test:browser:prebuilt") }
    refute step["continue-on-error"]
    %w[success failure symlink no_directory].each do |scenario|
      code = scenario == "success" ? 0 : 42
      Dir.mktmpdir do |dir|
        File.write("#{dir}/task", <<~'SH')
          #!/bin/sh
          [ "$*" = "host:test:browser:prebuilt PARTITION=2" ] || exit 93
          printf 'assertion failed: %020000d END_OF_ASSERTION\n' 9 >&2
          if [ "$SCENARIO" = symlink ] && [ -n "$MEDTRACKER_BROWSER_FAILURE_DIR" ]; then
            ln -s "$RUNNER_TEMP" "$MEDTRACKER_BROWSER_FAILURE_DIR/failure-1"
          fi
          exit "$RESULT"
        SH
        File.chmod(0o755, "#{dir}/task")
        env = { "PATH" => "#{dir}:#{ENV.fetch('PATH')}", "RESULT" => code.to_s,
                "RUNNER_TEMP" => scenario == "no_directory" ? "#{dir}/absent" : dir,
                "SCENARIO" => scenario, "GITHUB_OUTPUT" => "#{dir}/outputs" }
        command = step.fetch("run").gsub('${{ matrix.partition }}', "2")
        output, status = Open3.capture2e(env, "bash", "-eo", "pipefail", "-c", command)
        assert_equal code, status.exitstatus
        assert_includes output, "assertion failed: #{'9'.rjust(20_000, '0')} END_OF_ASSERTION"
        unless scenario == "failure"
          refute File.exist?(env["GITHUB_OUTPUT"])
          next
        end
        assert File.exist?(env["GITHUB_OUTPUT"]), "missing failure evidence directory"
        path = File.read(env["GITHUB_OUTPUT"]).strip.delete_prefix("diagnostics=")
        assert_equal dir, File.dirname(path)
        assert_equal ["runner.txt"], Dir.children(path)
        assert_equal "task_exit=42\n", File.read("#{path}/runner.txt")
      end
    end
  end

  def test_failure_artifacts_are_isolated_per_attempt
    upload = STEPS.find { |s| s.dig("with", "name")&.start_with?("browser-failures-") }
    refute_nil upload
    assert_equal "failure() && steps.journeys.outcome == 'failure' && steps.journeys.outputs.diagnostics != ''", upload["if"]
    assert_equal 'browser-failures-${{ matrix.partition }}-${{ github.run_attempt }}', upload.dig("with", "name")
    assert_equal 3, upload.dig("with", "retention-days")
    assert_equal %w[runner.txt failure-?/receipt.txt failure-?/layout.png].map { |file|
      '${{ steps.journeys.outputs.diagnostics }}/' + file
    }, upload.dig("with", "path").lines.map(&:chomp)
  end
end
