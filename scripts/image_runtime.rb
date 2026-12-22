require "json"
require "minitest/autorun"
require "net/http"
require "open3"
require "securerandom"
require "tmpdir"

class ImageRuntimeTest < Minitest::Test
  IMAGE = ENV.fetch("LOCO_IMAGE", "medtracker-loco:local")
  PREVIOUS = ENV["LOCO_PREVIOUS_IMAGE"]
  POSTGRES = "postgres:18-alpine@sha256:898c60cb390d1085bc97bdd6a1ae968757421df394b071848b52b1c09c89d6a5"
  RESTRICTED = %w[--read-only --cap-drop=ALL --security-opt=no-new-privileges=true].freeze

  def test_commands_load_shared_libraries
    [[], %w[start], %w[db], %w[scheduler]].each do |command|
      assert_includes docker("run", "--rm", "--pull=never", "--network=none", *RESTRICTED,
                             IMAGE, *command, "--help"), "Usage:"
    end
  end

  def test_unprivileged_runtime_configuration
    config = JSON.parse(docker("image", "inspect", "--format", "{{json .Config}}", IMAGE))
    assert_equal "65532:65532", config["User"]
    assert_equal "/app", config["WorkingDir"]
    assert_equal ["/app/med-tracker"], config["Entrypoint"]
    assert_equal %w[start --environment production], config["Cmd"]
  end

  def test_scheduler_records_require_one_complete_event
    event = { "event.name" => "medtracker.support_access.expired" }
    outcome = { "medtracker.outcome" => "success" }
    logs = [event, outcome].map { |attrs| JSON.generate(attributes: attrs) }.join("\n")
    refute records("noise\n#{logs}").any? { |record| expired?(record) }
    assert expired?("attributes" => event.merge(outcome))
    error = { "severity_text" => "ERROR", "scope" => { "name" => "loco_rs::scheduler" } }
    assert scheduler_error?(error)
    refute shell_error?(error)
    assert shell_error?(error.merge("attributes" => { "medtracker.telemetry.dropped_keys" => ["error"] }))
  end

  def test_versioned_assets_require_a_content_digest
    assert_match versioned("js/passkeys.js"), %(<script src="/assets/#{"a" * 64}/js/passkeys.js"></script>)
    refute_match versioned("js/passkeys.js"), '<script src="/assets/123/js/passkeys.js"></script>'
  end

  def test_production_boot_and_restricted_upgrade
    @network = "image-#{SecureRandom.uuid}"
    @containers = []
    subnet = ENV["LOCO_IMAGE_SUBNET"].to_s
    docker("network", "create", *(subnet.empty? ? [] : ["--subnet", subnet]), @network)
    begin
      start_database
      migrate
      docker("run", "--rm", *runtime, IMAGE, "scheduler", "--list", "--environment", "production")
      Dir.mktmpdir("image-scheduler-") do |dir|
        check_scheduler(dir, shell: false)
        check_scheduler(dir, shell: true)
      end
      server = start("server", *runtime, "--publish", "127.0.0.1::5150", IMAGE)
      worker = start("worker", *runtime, IMAGE, "start", "--worker", "--environment", "production")
      check_http(server)
      [server, worker].each do |name|
        assert_equal "true", docker("inspect", "--format", "{{.State.Running}}", name).strip, -> { docker("logs", name) }
      end
    ensure
      cleanup
    end
  end

  private

  def docker(*args, rejection: nil, timeout: 180)
    out, err, status = Open3.capture3("timeout", timeout.to_s, "docker", *args)
    if rejection
      refute status.success?, "docker #{args.first} unexpectedly succeeded"
      assert_match rejection, out + err
    elsif !status.success?
      raise "docker #{args.first} failed: #{out}#{err}"
    end
    args.first == "logs" ? out + "\n" + err : out
  end

  def start(suffix, *args)
    name = "#{@network}-#{suffix}"
    docker("run", "--detach", "--name", name, *args)
    @containers << name
    name
  end

  def cleanup
    failures = []
    commands = @containers.reverse.map { |name| ["rm", "--force", "--volumes", name] }
    commands << ["network", "rm", @network]
    commands.each do |args|
      docker(*args)
    rescue RuntimeError => error
      failures << error.message
    end
    assert_empty failures
  end

  def start_database
    @database = start("db", "--network", @network, "--tmpfs", "/var/lib/postgresql",
                      "--env", "POSTGRES_HOST_AUTH_METHOD=trust", "--env", "POSTGRES_DB=medtracker_image", POSTGRES)
    60.times do
      docker("exec", @database, "pg_isready", "-h", "127.0.0.1", "-U", "postgres", timeout: 10)
      return
    rescue RuntimeError
      sleep 1
    end
    flunk "Disposable PostgreSQL did not become ready"
  end

  def connection(user)
    ["--network", @network, *RESTRICTED, "--tmpfs", "/tmp:uid=65532,gid=65532",
     "--env", "MEDTRACKER_PUBLIC_HOST=https://medtracker.invalid",
     "--env", "MEDTRACKER_SESSION_KEY=#{"BwcH" * 21}Bw==",
     "--env", "AUTH_SESSION_SECRET=synthetic-image-test-secret-at-least-32-characters",
     "--env", "DATABASE_URL=postgres://#{user}@#{@database}/medtracker_image"]
  end

  def runtime
    connection("image_runtime")
  end

  def login(user, role)
    docker("exec", @database, "createuser", "-U", "postgres", "--login", "--inherit",
           "--no-superuser", "--no-createdb", "--no-createrole", "--member-of=#{role}", user)
  end

  def ledger
    docker("exec", @database, "pg_dump", "-U", "postgres", "-d", "medtracker_image",
           "--data-only", "--inserts", "--table=public.seaql_migrations").lines.grep(/^INSERT INTO/)
  end

  def migrate
    command = %w[db migrate --environment production]
    upgrade = !PREVIOUS.to_s.empty?
    docker("run", "--rm", *connection("postgres"), upgrade ? PREVIOUS : IMAGE, *command)
    if upgrade
      before = ledger
      refute_empty before, "Previous release must install its migration ledger"
      login("image_update", "med_tracker_owner")
      update = ["run", "--rm", *connection("image_update"), IMAGE, *command]
      docker(*update)
      after = ledger
      assert_empty before - after, "Upgrade lost migration entries"
      docker(*update)
      assert_equal after, ledger, "Repeating an upgrade changed the ledger"
    end
    login("image_runtime", "med_tracker_app")
    docker("run", "--rm", *runtime, IMAGE, *command, rejection: /permission denied/i) if upgrade
  end

  def records(logs)
    logs.each_line.map do |line|
      JSON.parse(line)
    rescue JSON::ParserError
      nil
    end.grep(Hash)
  end

  def expired?(record)
    record.dig("attributes", "event.name") == "medtracker.support_access.expired" &&
      record.dig("attributes", "medtracker.outcome") == "success"
  end

  def scheduler_error?(record)
    record["severity_text"] == "ERROR" && record.dig("scope", "name") == "loco_rs::scheduler"
  end

  def shell_error?(record)
    scheduler_error?(record) && record.dig("attributes", "medtracker.telemetry.dropped_keys")&.include?("error")
  end

  def check_scheduler(dir, shell:)
    config = File.join(dir, "scheduler.yaml")
    job = shell ? "explicit_shell:\n    run: echo synthetic\n    shell: true" : "expiry:\n    run: support-access-expire"
    File.write(config, "jobs:\n  #{job}\n    schedule: \"0 0 0 1 1 *\"\n    run_on_start: true\n")
    name = start(shell ? "explicit-shell" : "scheduler", *runtime,
                 "--mount", "type=bind,src=#{config},dst=/tmp/scheduler.yaml,readonly",
                 IMAGE, "scheduler", "--environment", "production", "--config", "/tmp/scheduler.yaml")
    if shell
      docker("run", "--rm", "--pull=never", "--network=none", "--entrypoint", "/bin/sh", IMAGE,
             "-c", "exit 0", rejection: /no such file or directory/i)
    end
    observed = 30.times.any? do
      logs = docker("logs", name)
      events = records(logs)
      refute events.any? { |e| scheduler_error?(e) }, logs unless shell
      next true if events.any? { |e| shell ? shell_error?(e) : expired?(e) }
      sleep 1
      false
    end
    assert observed, -> { "Missing scheduler event: #{docker("logs", name)}" }
    docker("kill", "--signal=SIGINT", name)
    assert_equal "0", docker("wait", name).strip
  end

  def versioned(asset)
    %r{/assets/[a-f0-9]{64}/#{Regexp.escape(asset)}(?=")}
  end

  def healthy?(client)
    client.get("/health").code == "200"
  rescue SystemCallError, IOError, Timeout::Error
    false
  end

  def check_http(server)
    port = Integer(docker("port", server, "5150").split(":").last)
    client = Net::HTTP.new("127.0.0.1", port, nil)
    client.open_timeout = client.read_timeout = 2
    healthy = 60.times.any? do
      next true if healthy?(client)
      sleep 1
      false
    end
    assert healthy, -> { "Production server did not become healthy: #{docker("logs", server)}" }
    client.open_timeout = client.read_timeout = 5
    login = client.get("/login")
    assert_equal "200", login.code
    assert_equal "no-store", login["cache-control"]
    assert_includes login.body, "<form"
    assets = %w[css/compiled.css js/app-navigation.js js/passkeys.js]
    urls = assets.map do |asset|
      assert_match versioned(asset), login.body
      login.body[versioned(asset)]
    end
    css = client.get(urls.first)
    assert_operator css.body.bytesize, :>, 1000
    fonts = css.body.scan(%r{url\(["']?\.\./(fonts/[a-z0-9./-]+\.woff2)["']?\)}).flatten.uniq
    refute_empty fonts
    prefix = urls.first.delete_suffix(assets.first)
    urls.concat(fonts.map { |font| prefix + font })
    urls.each do |url|
      response = client.get(url)
      assert_equal "200", response.code, url
      assert_equal "public, max-age=31536000, immutable", response["cache-control"], url
    end
    assert_equal "no-store", client.get("/static/css/compiled.css")["cache-control"]
    stale_version = "0" * 64
    stale_version = "1" * 64 if prefix.include?(stale_version)
    stale = client.get("/assets/#{stale_version}/js/passkeys.js")
    assert_equal "200", stale.code
    assert_equal "no-store", stale["cache-control"]
    [prefix + "js/missing.js", "/assets/retired/js/passkeys.js"].each do |url|
      response = client.get(url)
      assert_equal "404", response.code, url
      assert_equal "no-store", response["cache-control"], url
    end
  end
end
