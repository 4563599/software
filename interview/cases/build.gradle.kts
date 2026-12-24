// 在电脑上直接运行的案例。Android Studio 里打开文件，点 main 旁边的绿色三角就能运行。
apply(plugin = "org.jetbrains.kotlin.jvm")

configure<org.jetbrains.kotlin.gradle.dsl.KotlinJvmProjectExtension> {
    compilerOptions.jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
}
configure<JavaPluginExtension> {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}
tasks.withType<JavaCompile>().configureEach { options.encoding = "UTF-8" }

// 中文不乱码；内存给小一点，方便看内存相关的案例；允许案例查看集合的内部
tasks.withType<JavaExec>().configureEach {
    maxHeapSize = "256m"
    jvmArgs("-Dfile.encoding=UTF-8", "-Dstdout.encoding=UTF-8", "-Dstderr.encoding=UTF-8",
        "--add-opens=java.base/java.util=ALL-UNNAMED", "--add-opens=java.base/java.lang=ALL-UNNAMED")
}

dependencies {
    add("implementation", "org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2")
    add("testImplementation", "junit:junit:4.13.2")
}

// run.bat U01：把每个测试的名字和结果都打印出来
tasks.withType<Test>().configureEach {
    defaultCharacterEncoding = "UTF-8"
    testLogging { events("passed", "failed"); exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL }
}
