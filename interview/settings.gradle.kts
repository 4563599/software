pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "interview"
include(":cases")   // Java、Kotlin、算法、设计模式、网络：在电脑上直接运行
include(":app")     // Android 案例：装到手机上看效果
