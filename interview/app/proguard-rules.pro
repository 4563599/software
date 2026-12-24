# 案例页面是按名字创建的，名字不能变
-keep class com.demo.cases.A** { <init>(); }
-dontwarn org.conscrypt.**
-dontwarn org.bouncycastle.**
-dontwarn org.openjsse.**
# 案例 A48：补丁要按名字替换这个类
-keep class com.demo.cases.BuggyPrice { *; }
# 案例 A50、A52：靠反射找带注解的方法和变量
-keepattributes *Annotation*
-keepclassmembers class * { @com.demo.cases.Listen <methods>; @com.demo.cases.Bind <fields>; }
# 案例 A56：接口上的注解要留着
-keep interface com.demo.cases.A56_Tracking$Shop { *; }
-keep @interface com.demo.cases.**
# 案例 A36：不保留的话，混淆会把“只写不读”的静态变量删掉，就看不到泄漏了
-keep class com.demo.cases.LeakActivity* { *; }
-keep class com.demo.cases.Manager { *; }
# Java、Kotlin 案例：按名字找 main 方法，有的案例还要用反射看自己的类，所以全部保留
-keep class com.demo.basics.**, com.demo.collections.**, com.demo.threads.**, com.demo.jvm.**, com.demo.algorithms.**, com.demo.patterns.**, com.demo.network.**, com.demo.testing.**, com.demo.k0*.**, com.demo.k1*.**, com.demo.k2*.** { *; }
-keepattributes Signature, InnerClasses, EnclosingMethod
# 只能在电脑上运行的案例用到的类，手机上没有
-dontwarn java.lang.management.**
-dontwarn com.sun.**
