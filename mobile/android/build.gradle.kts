// Top-level build file where you can add configuration options common to all sub-projects/modules.
plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.compose.compiler) apply false
    alias(libs.plugins.kotlin.serialization) apply false
    alias(libs.plugins.kotlin.jvm) apply false
}

extra.set("productWordmark",
    rootProject.file("../../assets/wordmark.txt").readText().trim().also { name ->
        require(name.matches(Regex("""[\p{javaAlphabetic}\p{N}][\p{javaAlphabetic}\p{N} -]*"""))) { "Invalid product wordmark" }
    }
)
