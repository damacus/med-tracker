#!/usr/bin/env fish

set -l root (mktemp -d)
or exit 1
function cleanup --on-event fish_exit --no-scope-shadowing
    rm -rf "$root"
end

for scenario in valid missing-wrapper missing-build missing-launcher missing-jar unknown-version conflicting-target commented-target
    set -l package "$root/$scenario"
    set -l wrapper "$package/gradle/wrapper/gradle-wrapper.properties"
    mkdir -p (dirname "$wrapper")
    touch "$package/gradle/wrapper/gradle-wrapper.jar" "$package/gradlew" "$package/build.gradle"
    echo 'distributionUrl=https://services.gradle.org/distributions/gradle-8.14.3-bin.zip' > "$wrapper"
    switch $scenario
        case missing-wrapper
            rm "$wrapper"
        case missing-build
            rm "$package/build.gradle"
        case missing-jar
            rm "$package/gradle/wrapper/gradle-wrapper.jar"
        case missing-launcher
            rm "$package/gradlew"
        case unknown-version
            echo 'distributionUrl=nightly' > "$wrapper"
        case commented-target
            printf "%s\n" "/*" "sourceCompatibility = JavaVersion.VERSION_24" "targetCompatibility = JavaVersion.VERSION_24" "*/" > "$package/build.gradle"
        case conflicting-target
            echo 'targetCompatibility = JavaVersion.VERSION_17' > "$package/build.gradle"
    end
    fish (dirname (status filename))/configure-kotlin.fish "$package" 2>"$root/errors"
    set -l result $status
    if test "$scenario" = valid
        test $result -eq 0; or begin; cat "$root/errors"; exit 1; end
        grep -Fq 'gradle-9.8.0-bin.zip' "$wrapper"; or exit 1
        for setting in sourceCompatibility targetCompatibility
            grep -Fq "$setting = JavaVersion.VERSION_24" "$package/build.gradle"; or exit 1
        end
    else if test $result -eq 0; or not grep -Eq 'build.gradle|gradle-wrapper.properties|gradle-wrapper.jar|gradlew' "$root/errors"
        echo "Expected a Gradle configuration error for $scenario" >&2
        cat "$root/errors" >&2
        exit 1
    end
end
