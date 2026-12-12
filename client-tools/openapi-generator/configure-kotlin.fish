#!/usr/bin/env fish

set -l wrapper "$argv[1]/gradle/wrapper/gradle-wrapper.properties"
set -l build "$argv[1]/build.gradle"
for file in "$wrapper" "$argv[1]/gradle/wrapper/gradle-wrapper.jar" "$build" "$argv[1]/gradlew"
    if not test -f "$file"
        echo "Missing generated Kotlin file: $file" >&2
        exit 1
    end
end

set -l distribution gradle-9.8.0-bin.zip
set -l target JavaVersion.VERSION_24
sed -i.bak "/^distributionUrl=/s|distributions/gradle-[0-9][0-9.]*-[a-z]*\.zip\$|distributions/$distribution|" "$wrapper"
or exit 1
rm -f "$wrapper.bak"
set -l urls (grep '^distributionUrl=' "$wrapper")
if test (count $urls) -ne 1; or not string match -q "*/distributions/$distribution" -- "$urls"
    echo "Expected $distribution in $wrapper" >&2
    exit 1
end

if grep -Eq '(source|target)Compatibility' "$build"
    echo "Unexpected compatibility settings in $build. Review the generated template before pinning $target." >&2
    exit 1
end

echo "
java {
    sourceCompatibility = $target
    targetCompatibility = $target
}" >> "$build"
or exit 1

for setting in sourceCompatibility targetCompatibility
    if not grep -Fxq "    $setting = $target" "$build"
        echo "Expected $setting set to $target in $build" >&2
        exit 1
    end
end
