plugins {
    java
}

group = "com.hybridmc"
// Empty version keeps the output name stable: build/libs/bukkit-shim.jar
version = ""

java {
    sourceCompatibility = JavaVersion.VERSION_21
    targetCompatibility = JavaVersion.VERSION_21
}

tasks.jar {
    manifest {
        attributes(
            "Implementation-Title" to "HybridMC-RS Bukkit Shim",
            "Implementation-Version" to "0.1.0",
        )
    }
}
