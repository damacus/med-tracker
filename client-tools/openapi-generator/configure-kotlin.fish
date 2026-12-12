#!/usr/bin/env fish

set -l wrapper "$argv[1]/gradle/wrapper/gradle-wrapper.properties"
set -l build "$argv[1]/build.gradle"
for file in "$wrapper" "$argv[1]/gradle/wrapper/gradle-wrapper.jar" "$build" "$argv[1]/gradlew"
    if not test -f "$file"
        echo "Missing generated Kotlin file: $file" >&2
        exit 1
    end
end

sed -i.bak '/^distributionUrl=/s|distributions/gradle-[0-9][0-9.]*-[a-z]*\.zip$|distributions/gradle-9.8.0-bin.zip|' "$wrapper"
or exit 1
rm -f "$wrapper.bak"
if not string match -qr '^distributionUrl=.*\/distributions/gradle-9\.8\.0-bin\.zip$' -- (grep '^distributionUrl=' "$wrapper" | string collect)
    echo "Expected Gradle 9.8.0 in $wrapper" >&2
    exit 1
end

if not grep -Eq '(source|target)Compatibility' "$build"
    echo '
java {
    sourceCompatibility = JavaVersion.VERSION_24
    targetCompatibility = JavaVersion.VERSION_24
}' >> "$build"
    or exit 1
end

for setting in sourceCompatibility targetCompatibility
    if not string match -qr "^\s*$setting\s*=\s*JavaVersion\.VERSION_24\s*\$" -- (grep "$setting" "$build" | string collect)
        echo "Expected $setting set to Java 24 in $build" >&2
        exit 1
    end
end
