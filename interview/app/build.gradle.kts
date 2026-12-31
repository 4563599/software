plugins { id("com.android.application") }

android {
    namespace = "com.demo"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.demo.cases"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"
    }
    buildTypes {
        release {
            // 混淆和瘦身：运行 gradlew :app:assembleRelease，和 debug 包比大小、比类名（案例 A43）
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("debug")   // 只是学习用，正式发布要用自己的签名
        }
    }
    lint { checkReleaseBuilds = false }
    buildFeatures {
        aidl = true         // 案例 A45 跨进程通信
        buildConfig = true
    }
    compileOptions {
        // 用 Java 8：公司电脑上，更高的版本会多一步生成文件，那个文件被加密后编译不过
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    // 把案例源码也打进包里，手机上点“看代码”就能看到
    sourceSets["main"].assets.directories.addAll(listOf("src/main/java", "../cases/src/main/java", "../cases/src/main/kotlin", "../cases/src/test/java"))
}

dependencies {
    implementation(project(":cases"))      // Java、Kotlin 案例，和电脑上运行的是同一份代码
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.activity:activity-ktx:1.12.4")
    implementation("androidx.fragment:fragment-ktx:1.8.9")
    implementation("com.google.android.material:material:1.13.0")
    implementation("androidx.constraintlayout:constraintlayout:2.2.1")
    implementation("androidx.recyclerview:recyclerview:1.4.0")
    implementation("androidx.viewpager:viewpager:1.0.0")
    implementation("androidx.viewpager2:viewpager2:1.0.0")
    implementation("androidx.customview:customview:1.1.0")
    implementation("androidx.localbroadcastmanager:localbroadcastmanager:1.0.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-ktx:2.10.0")
    implementation("androidx.lifecycle:lifecycle-livedata-ktx:2.10.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("com.github.bumptech.glide:glide:4.15.1")
    implementation("io.reactivex.rxjava3:rxjava:3.1.1")
}
