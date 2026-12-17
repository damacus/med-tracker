def harnesses(filter):
  .["rust-binaries"] | to_entries[] | select(filter) | .value["binary-path"]
  | ltrimstr(env.PWD + "/")
  | if startswith("target/") then . else error("test binary outside target") end;

if $job == "loco_unit" then
  harnesses(.value.kind == "lib")
elif $job == "loco_integration" then
  harnesses(.value.kind == "test"),
  "target/debug/med-tracker",
  "target/debug/examples/api-fixtures"
elif $job == "loco_browser" then
  harnesses(.key == "med-tracker" or .key == "med-tracker::browser"),
  "target/debug/med-tracker",
  "target/playwright-driver"
else
  error("unknown host test job")
end
