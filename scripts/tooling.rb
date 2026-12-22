require "minitest/autorun"
require "open3"
require "tmpdir"

class ToolingTest < Minitest::Test
  def checked(*args, **options)
    output, status = Open3.capture2e(*args, **options)
    assert status.success?, output
    output
  end

  def dry(*args, env: {})
    checked(env, "task", "--dry", "--verbose", *args)
  end

  def mock(directory, name, body)
    path = File.join(directory, name)
    File.write(path, "#!/bin/sh\n#{body}\n")
    File.chmod(0o755, path)
  end

  def with_mocks
    Dir.mktmpdir do |dir|
      log = File.join(dir, "calls")
      yield dir, log, { "PATH" => "#{dir}:#{ENV.fetch('PATH')}", "LOG" => log }
    end
  end

  def test_host_and_container_tools
    ci = File.read(".github/workflows/ci.yml")
    browser = ci.split("\n  loco_browser:\n").fetch(1).split("NEXTEST_PROFILE: browser-ci").first
    ["S3_BUCKET: scanner-fixture", "AWS_REGION: us-east-1", "AWS_ACCESS_KEY_ID: storage-smoke-access",
     "AWS_SECRET_ACCESS_KEY: storage-smoke-secret", 'echo "S3_ENDPOINT=http://127.0.0.1:${STORAGE_PORT}" >> "$GITHUB_ENV"'].each do |setting|
      assert_includes browser, setting
    end
    docker = File.read("Dockerfile")
    pin = docker[/cargo install --locked cargo-nextest --version (\S+)/, 1]
    refute_nil pin
    assert_equal [pin], ci.scan(/cargo-nextest@(\S+)/).flatten.uniq
    assert_includes ci, "task host:test:unit"
    assert_includes File.read("Taskfiles/host.yml"), "cargo clippy"
    refute_match(/eq \(\.CI|compose_workflows/, File.read("Taskfile.yml"))
    refute_match(/task_linux|COPY Taskfiles/, docker)
    refute_match(/task --dir|container.yml/, File.read("compose.local.yaml"))
    refute File.exist?("scripts/compose_workflows.py")
    seed = File.read("tests/persistence.rs")
    refute_includes seed, 'Command::new("task")'
    assert_includes seed, 'Command::new(env!("CARGO_BIN_EXE_med-tracker"))'
  end

  def test_public_test_propagates_failure_and_always_cleans_up
    %w[0 1].each do |fail|
      with_mocks do |dir, log, env|
        mock(dir, "curl", "exit 0")
        mock(dir, "docker", <<~'SH')
          echo "$*" >> "$LOG"
          case " $* " in
            *" info "*) echo arm64 ;;
            *" port "*) echo 127.0.0.1:19000 ;;
            *" psql "*) echo 1 ;;
            *" nextest "*" --test * "*) if [ "$FAIL" = 1 ]; then exit 42; fi ;;
          esac
        SH
        output, status = Open3.capture2e(env.merge("FAIL" => fail, "TARGET" => "", "FILTER" => ""), "task", "test")
        assert_equal fail == "0", status.success?, output
        commands = File.readlines(log).map { |line| line.split("--no-deps tool ")[1] }.compact
        cleanup, tests = commands.partition { |cmd| cmd.include?("api-fixtures -- cleanup") }
        assert_equal 1, cleanup.size
        assert_equal fail == "1" ? 4 : 6, tests.size
        id = tests[3][/MEDTRACKER_TEST_RUN_ID=\S+/]
        refute_nil id
        assert_includes cleanup.first, id
        assert_match(/nextest.*--lib/, tests[0])
        assert_match(/^node --test/, tests[1])
        assert_match(/cargo test.*--doc/, tests[2])
        assert_match(/nextest.*--profile api.*--test \*/, tests[3])
        next if fail == "1"

        assert_match(/template_concurrency.*--ignored --exact/, tests[4])
        assert_match(/nextest.*--test browser.*--run-ignored only/, tests[5])
      end
    end
  end

  def test_owned_host_suites_scope_compose_operations_and_report_the_project
    projects = %w[integration browser].flat_map do |suite|
      %w[none setup test].map do |failure|
        with_mocks do |dir, log, env|
          File.write(File.join(dir, "Taskfile.yml"), <<~YAML)
            version: "3"
            silent: true
            includes:
              host: #{File.expand_path("Taskfiles/host.yml").inspect}
            tasks:
              frontend:prepare:
                cmds: [true]
              foundation:db-port:
                cmds: [{task: "host:foundation:db-port"}]
              foundation:storage-port:
                cmds: [{task: "host:foundation:storage-port"}]
              foundation:storage-init:
                cmds: [{task: "host:foundation:storage-init"}]
          YAML
          mock(dir, "docker", <<~'SH')
            echo "$*" >> "$LOG"
            case "$*" in
              *" up "*" postgres") if [ "$FAILURE" = setup ]; then exit 41; fi ;;
              *" port postgres 5432") echo 127.0.0.1:19001 ;;
              *" port rustfs 9000") echo 127.0.0.1:19002 ;;
            esac
          SH
          mock(dir, "curl", "exit 0")
          mock(dir, "cargo", <<~'SH')
            echo "cargo $*" >> "$LOG"
            if [ "$1" = nextest ] && [ "$FAILURE" = test ]; then exit 42; fi
          SH
          output, status = Open3.capture2e(
            env.merge("FAILURE" => failure, "COMPOSE_PROJECT_NAME" => "existing-project",
                      "MEDTRACKER_OWNED_DATABASE" => nil),
            "task", "--exit-code", "host:test:#{suite}", "TARGET=care_api", "FILTER=fixture",
            chdir: dir
          )
          assert_equal({ "none" => 0, "setup" => 41, "test" => 42 }.fetch(failure), status.exitstatus, output)
          calls = File.readlines(log, chomp: true)
          compose = calls.grep(/^compose /)
          project = compose.first[/ -p (\S+)/, 1]
          prefix = suite == "integration" ? "http" : "browser"
          assert_match(/\Amtloco-#{prefix}-[0-9a-f-]{36}\z/, project)
          assert_equal [project], compose.map { |call| call[/ -p (\S+)/, 1] }.uniq
          assert_equal [compose.last], compose.grep(/ down /)
          assert_match(/ up -d --wait postgres\z/, compose.first)
          assert_match(/ down --volumes\z/, calls.last)
          assert_equal failure == "setup" ? 0 : 1, calls.grep(/^cargo nextest /).size
          assert_includes output, "Owned Compose project: #{project}"
          project
        end
      end
    end
    assert_equal projects, projects.uniq
  end

  def test_compose_runs_from_repository_root
    with_mocks do |dir, log, env|
      mock(dir, "docker", 'case "$1" in info) echo arm64 ;; compose) pwd -P >> "$LOG" ;; esac')
      %w[dev test prod].each { |profile| checked(env, "task", "#{profile}:build") }
      assert_equal [Dir.pwd] * 3, File.readlines(log, chomp: true)
    end
  end

  def test_compose_guards
    source = File.read("Taskfiles/compose.yml")
    refute_match(/HTTP_PORT|ORIGIN/, source.split("  COMPOSE:").fetch(1).split("  APP:").first)
    assert_includes source, 'test "{{.ENV}}" = prod || printf "http://127.0.0.1:'
    assert_match(/MT_HTTP_PORT={{.HTTP_PORT.*MT_PUBLIC_ORIGIN={{.ORIGIN/, source)
    assert_includes source, "Reset requires CONFIRM={{.PROJECT}}"
    assert_includes source, "docker volume rm {{.PROJECT}}_database {{.PROJECT}}_scanner-data {{.PROJECT}}_scanner-logs"
    refute_match(/node -e|task .*internal:|down --volumes|docker volume prune/, source)
    refute_match(/  seed:|  reset:/, File.read("Taskfiles/prod.yml"))
    provision = source.split("  provision:").fetch(1).split("  data-check:").first
    assert_includes provision, "set -eu"
    assert_match(/if \[ -z "\$exists" \]; then.*createuser -U medtracker --login --inherit --no-superuser --no-createdb --no-createrole --member-of=med_tracker_app medtracker_runtime/m, provision)
    assert_includes provision, "ALTER ROLE medtracker_runtime NOBYPASSRLS PASSWORD 'synthetic_local_runtime_password'"
    assert_includes provision, "rolcanlogin AND rolinherit AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolbypassrls"
    assert_includes provision, "pg_has_role('medtracker_runtime', 'med_tracker_app', 'MEMBER')"
    assert_match(/test "\$restricted" = t \|\|.*refusing to alter an existing role/, provision)
  end

  def test_focused_arguments_and_service_selection
    unit = dry("test:unit", "TARGET=med-tracker", "FILTER=public_origin")
    assert_match(/nextest.*--package.*med-tracker.*public_origin/m, unit)
    refute_match(/up.*postgres|up.*rustfs/, unit)
    %w[integration browser].each do |kind|
      output = dry("test:#{kind}", "TARGET=requests", "FILTER=two words")
      assert_match(/run --rm --no-deps tool .*cargo nextest.*--test requests.*'two words'/, output)
      assert_equal kind == "integration", output.include?("--profile api")
      assert_includes output, "up -d --wait postgres rustfs"
      refute_includes output, "] task test:run"
    end
    combined = dry("test:integration", "TARGET=care_doses", "--", "--test", "care_medications")
    assert_match(/nextest.*--test care_doses.*--test care_medications/, combined)
  end

  def config(profile, query, capture: nil, threads: nil)
    project = "tooling-#{profile}"
    env = {
      "MT_PROJECT" => project, "MT_TOOL_TARGET" => profile == "test" ? "test" : "development",
      "MT_TARGET_CACHE" => "checkout-target-linux-arm64", "MT_CARGO_REGISTRY_CACHE" => "mt-cargo-registry-v1",
      "MT_CARGO_GIT_CACHE" => "mt-cargo-git-v1", "MT_BROWSER_CACHE" => "mt-browser-linux-arm64-ubuntu26-v1",
      "NEXTEST_TEST_THREADS" => threads, "MEDTRACKER_CAPTURE_MAIL" => capture,
      "MEDTRACKER_SMTP_PORT" => "31025", "MEDTRACKER_INVITATION_MAIL_FROM" => "Synthetic <invitation@example.test>"
    }
    args = ["docker", "compose", "--env-file", "/dev/null", "-p", project, "-f", "compose.yaml",
            "-f", "compose.local.yaml", "--profile", profile]
    args += ["--profile", "local-mail"] if capture
    json, error, status = Open3.capture3(env, *args, "config", "--format", "json")
    assert status.success?, error
    checked("jq", "-er", "--arg", "capture", capture.to_s, query, stdin_data: json)
  end

  def test_caches_are_shared_and_databases_are_isolated
    fields = <<~JQ
      select(.services.tool.environment.NEXTEST_TEST_THREADS=="3") |
      [.volumes.target, .volumes["cargo-registry"], .volumes["cargo-git"], .volumes["browser-cache"]] as $cache |
      select(all($cache[]; .external == true)) | ($cache[].name), .volumes.database.name
    JQ
    dev = config("dev", 'select(.services["dev-builder"].command | join(" ") | contains("cargo install") and (contains("task ") | not)) | ' + fields, threads: "3")
    test = config("test", 'select(all(.services.tool.volumes[]; .type!="bind")) | ' + fields, threads: "3")
    assert_equal dev.lines.take(4), test.lines.take(4)
    refute_equal dev.lines.last, test.lines.last
    config("test", ".services.tool.environment.NEXTEST_TEST_THREADS == null")
    assert_match(/FROM scratch AS runtime.*USER 65532:65532/m, File.read("Dockerfile"))
  end

  def test_production_storage
    config("prod", <<~JQ)
      all((.services.app,.services.scheduler); .environment |
        .ACTIVE_STORAGE_S3_ENDPOINT == "http://rustfs:9000" and .ACTIVE_STORAGE_S3_BUCKET == "medtracker-fixture" and
        .ACTIVE_STORAGE_S3_REGION == "us-east-1" and .ACTIVE_STORAGE_S3_ACCESS_KEY_ID == "storage-smoke-access" and
        .ACTIVE_STORAGE_S3_SECRET_ACCESS_KEY == "storage-smoke-secret" and .ACTIVE_STORAGE_S3_FORCE_PATH_STYLE == "true" and
        .S3_ENDPOINT == "http://rustfs:9000" and .S3_BUCKET == "scanner-fixture" and .AWS_REGION == "us-east-1" and
        .AWS_ACCESS_KEY_ID == "storage-smoke-access" and .AWS_SECRET_ACCESS_KEY == "storage-smoke-secret")
    JQ
  end

  def test_local_mail_capture_is_opt_in
    %w[false true].each do |capture|
      config("dev", <<~JQ, capture: capture)
        .services as $s | $s["dev-app"].environment |
        .MEDTRACKER_CAPTURE_MAIL == $capture and .MEDTRACKER_SMTP_HOST == "mailpit" and .MEDTRACKER_SMTP_PORT == "31025" and
        .MEDTRACKER_INVITATION_MAIL_FROM == "Synthetic <invitation@example.test>" and
        $s.mailpit.environment.MP_SMTP_BIND_ADDR == "0.0.0.0:31025" and
        any($s.mailpit.ports[]; .target==31025 and .host_ip=="127.0.0.1")
      JQ
      log = dry("dev:up", env: { "PORTLESS" => "0", "PORT" => "15150", "MEDTRACKER_CAPTURE_MAIL" => capture })
      mail = log.index("--profile local-mail up -d --wait mailpit")
      if capture == "true"
        refute_nil mail
        assert_operator mail, :<, log.index("up -d dev-frontend dev-builder dev-app dev-scheduler")
      else
        assert_nil mail
      end
    end
    assert_includes dry("dev:down", env: { "PORTLESS" => "0", "MEDTRACKER_CAPTURE_MAIL" => "false" }), "--profile local-mail down"
  end

  def test_mail_failure_preserves_status_and_cleans_only_its_own_project
    { "none" => 0, "up" => 41, "port" => 2, "test" => 42 }.each do |failure, code|
      with_mocks do |dir, log, env|
        mock(dir, "docker", <<~'SH')
          echo "$*" >> "$LOG"
          case "$*" in
            *" up "*) if [ "$FAIL" = up ]; then exit 41; fi ;;
            *" 5432") echo 127.0.0.1:19001 ;;
            *" 9000") echo 127.0.0.1:19002 ;;
            *" 1025") if [ "$FAIL" = port ]; then echo :0; else echo 127.0.0.1:19003; fi ;;
            *" 8025") echo 127.0.0.1:19004 ;;
          esac
        SH
        mock(dir, "task", <<~'SH')
          if [ "$1" = host:test:browser ]; then
            echo "$* $DATABASE_URL $MEDTRACKER_SMTP_PORT $MEDTRACKER_MAILPIT_URL $MEDTRACKER_OWNED_DATABASE" >> "$LOG"
            if [ "$FAIL" = test ]; then exit 42; fi
          fi
        SH
        output, status = Open3.capture2e(env.merge("FAIL" => failure), "fish", "--no-config", "scripts/invitation_mail.fish")
        assert_equal code, status.exitstatus, output
        calls = File.readlines(log)
        projects = calls.grep(/^compose /).map { |line| line[/ -p (\S+)/, 1] }.uniq
        assert_equal 1, projects.size
        assert_match(/^mtloco-mail-[0-9a-f-]+$/, projects.first)
        assert_match(/down --volumes$/, calls.last)
        acceptance = calls.grep(/^host:test:browser/)
        if %w[up port].include?(failure)
          assert_empty acceptance
        else
          assert_includes acceptance.first, "TARGET=invitation_mail"
          assert_includes acceptance.first, "postgres://medtracker:medtracker_password@127.0.0.1:19001/medtracker_loco 19003 http://127.0.0.1:19004 1"
        end
      end
    end
  end
end

class WhitespaceTest < Minitest::Test
  def setup
    @dir = Dir.mktmpdir("medtracker whitespace-")
    @repo = File.join(@dir, "repo")
    Dir.mkdir(@repo)
    @temp = File.join(@dir, "temporary")
    Dir.mkdir(@temp)
    @env = { "TMPDIR" => @temp, "GIT_CONFIG_NOSYSTEM" => "1", "GIT_CONFIG_GLOBAL" => "/dev/null" }
    %w[INDEX_FILE DIR WORK_TREE COMMON_DIR OBJECT_DIRECTORY ALTERNATE_OBJECT_DIRECTORIES].each do |key|
      @env["GIT_#{key}"] = nil
    end
    git("init", "-b", "feature")
    git("config", "user.name", "Whitespace Test")
    git("config", "user.email", "whitespace@example.invalid")
    write("tracked.txt", "clean\n")
    write(".gitignore", "ignored*\n")
    commit
  end

  def teardown
    FileUtils.remove_entry(@dir)
  end

  def git(*args)
    output, status = Open3.capture2e(@env, "git", *args, chdir: @repo)
    assert status.success?, output
    output
  end

  def commit
    git("add", ".")
    git("-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false", "commit", "-m", "fixture")
  end

  def write(name, text)
    File.write(File.join(@repo, name), text)
  end

  def check(*args, success: true, env: {}, code: nil)
    index = File.join(@repo, ".git/index")
    before = File.binread(index)
    objects = git("count-objects", "-v")
    helper = File.expand_path("check_whitespace.fish", __dir__)
    output, status = Open3.capture2e(@env.merge(env), "fish", "--no-config", helper, *args, chdir: @repo)
    assert_equal before, File.binread(index)
    assert_equal objects, git("count-objects", "-v")
    assert_empty Dir.children(@temp)
    assert_equal success, status.success?, output
    assert_equal code, status.exitstatus if code
    output
  end

  %w[staged unstaged new staged_fixed].each do |state|
    define_method("test_whitespace_#{state}") do
      name = state == "new" ? "new file.txt" : "tracked.txt"
      write(name, "bad \n\n")
      git("add", name) if state.start_with?("staged")
      write(name, "fixed\n") if state == "staged_fixed"
      output = check(success: false)
      assert_match(/trailing whitespace|new blank line at EOF/, output)
      assert_includes output, name
    end
  end

  def test_whitespace_attributes_and_ignored_files
    write("new file.txt", "clean\n")
    write("ignored.txt", "ignored \n\n")
    write("staged.txt", "clean\n")
    git("add", "staged.txt")
    File.delete(File.join(@repo, "tracked.txt"))
    write(".gitattributes", "preserved.txt -whitespace\n")
    write("preserved.txt", "preserved \n\n")
    check
  end

  def test_whitespace_preserves_split_indexes
    git("config", "core.splitIndex", "true")
    git("update-index", "--split-index")
    indexes = -> { Dir.glob(File.join(@repo, ".git/sharedindex.*")).sort.map { |path| [path, File.binread(path)] } }
    before = indexes.call
    refute_empty before
    write("new file.txt", "clean\n")
    check
    assert_equal before, indexes.call
  end

  def test_whitespace_explicit_and_missing_bases
    git("branch", "parent-feature")
    write("branch.txt", "branch \n")
    commit
    git("checkout", "parent-feature")
    write("parent.txt", "parent\n")
    commit
    git("checkout", "feature")
    check
    assert_includes check("parent-feature", success: false), "branch.txt"
    assert_includes check("missing-base", success: false), "missing-base"
  end

  def test_whitespace_failed_add
    git("config", "filter.reject.clean", "false")
    git("config", "filter.reject.required", "true")
    write(".gitattributes", "rejected.txt filter=reject\n")
    write("rejected.txt", "clean\n")
    assert_match(/filter.*failed/, check(success: false))
  end

  def test_whitespace_interrupted
    path = File.join(@dir, "git")
    File.write(path, <<~'SH')
      #!/bin/sh
      case " $* " in *" add "*) kill -TERM "$PPID"; exit 0 ;; esac
      PATH="$REAL_PATH" exec git "$@"
    SH
    File.chmod(0o755, path)
    check(success: false, code: 143, env: { "REAL_PATH" => ENV.fetch("PATH"), "PATH" => "#{@dir}:#{ENV.fetch('PATH')}" })
  end
end
