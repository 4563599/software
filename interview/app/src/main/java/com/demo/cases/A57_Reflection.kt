package com.demo.cases

import android.app.Activity
import android.os.Build
import com.demo.*

/**
 * A57 Android 9 起对反射的限制
 * 场景：以前用反射调系统里隐藏的方法，升级后突然找不到了。
 */
class A57_Reflection : CasePage() {
    override fun build() {
        title("1. 用反射找系统的方法")
        buttons("都试一遍" to {
            // ① 公开的：没问题
            attempt("公开的 Activity.finish") { Activity::class.java.getDeclaredMethod("finish") }
            // ② 灰名单：现在还能用
            attempt("灰名单 ActivityThread.currentActivityThread") { Class.forName("android.app.ActivityThread").getDeclaredMethod("currentActivityThread").invoke(null)!!.javaClass.simpleName }
            attempt("灰名单 Activity 的变量 mCalled") { Activity::class.java.getDeclaredField("mCalled") }
            // ③ 黑名单：假装没有这个方法
            attempt("黑名单 VMRuntime.setHiddenApiExemptions") { Class.forName("dalvik.system.VMRuntime").getDeclaredMethod("setHiddenApiExemptions", Array<String>::class.java) }
            attempt("黑名单 Activity 的变量 mIsInPictureInPictureMode") { Activity::class.java.getDeclaredField("mIsInPictureInPictureMode") }
            log("被限制的会说“找不到”（NoSuchMethod、NoSuchField），其实就在那里")
        })

        title("2. 一共藏了多少")
        buttons("数一数 Activity" to {
            val fields = Activity::class.java.declaredFields
            log("能看到的变量 ${fields.size} 个，方法 ${Activity::class.java.declaredMethods.size} 个。隐藏的不会列出来")
        })

        title("3. 网上说的“套两层反射”")
        buttons("试试还行不行" to {
            attempt("元反射") {
                val find = Class::class.java.getDeclaredMethod("getDeclaredMethod", String::class.java, arrayOf<Class<*>>()::class.java)
                // ④ 让系统的类 Class 替我去找，系统以为是自己人
                find.invoke(Class.forName("dalvik.system.VMRuntime"), "setHiddenApiExemptions", arrayOf<Class<*>>(Array<String>::class.java))
            }
            log(if (Build.VERSION.SDK_INT >= 30) "这台是 Android ${Build.VERSION.RELEASE}：Android 11 起，这个办法也被堵上了" else "这台是 Android ${Build.VERSION.RELEASE}：9 和 10 上还能用，11 起就不行了")
        })
        text("名单分三种：公开的随便用；灰名单现在能用，以后可能不行；黑名单直接找不到。\n\n真正的办法是换成公开的 API，或者给谷歌提需求。绕过去的写法，下个系统版本可能就崩了。\n\n自己类里的私有方法不受影响，反射照样能用（案例 J05）。")
    }

    private fun attempt(name: String, work: () -> Any?) = try { good("$name：可以${work()?.let { if (it is String) "，得到 $it" else "" } ?: ""}") } catch (e: Throwable) { bad("$name：${((e as? java.lang.reflect.InvocationTargetException)?.targetException ?: e).javaClass.simpleName}") }
}
