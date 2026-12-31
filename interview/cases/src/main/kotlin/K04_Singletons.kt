package com.demo.k04

import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * K04 Kotlin 的单例
 * 场景：日志工具不需要参数；数据库需要传一个路径。
 * 看什么：每种写法什么时候才创建；20 个线程同时用，创建了几次。
 */
// 1. 一个 object 就是单例
object Logger {
    init { println("    [Logger 创建了]") }
    fun log(text: String) = println("    日志：$text")
}

// 2. 第一次用到才创建，默认就是线程安全的
class Config private constructor() {
    init { created++; Thread.sleep(5) }
    companion object {
        var created = 0
        val instance by lazy { Config() }
    }
}

// 3. 需要参数：双重检查
class Database private constructor(val path: String) {
    init { created++; Thread.sleep(5) }
    companion object {
        var created = 0
        // 关键：volatile
        @Volatile private var instance: Database? = null
        fun get(path: String): Database = instance ?: synchronized(this) {
            // 关键：进来之后再看一次
            instance ?: Database(path).also { instance = it }
        }
    }
}

fun race(work: () -> Unit) {
    val pool = Executors.newFixedThreadPool(20)
    repeat(20) { pool.execute(work) }
    pool.shutdown()
    pool.awaitTermination(5, TimeUnit.SECONDS)
}

fun main() {
    println("== 1. object：第一次用到时创建 ==")
    println("  程序已经开始了，Logger 还没有创建")
    // ① 第一次用到，这时才创建
    Logger.log("第一次用")
    Logger.log("第二次用")
    println("  在 Java 里要写 Logger.INSTANCE.log(...)：${Logger::class.java.getField("INSTANCE").name}")

    println("\n== 2. by lazy：20 个线程同时用 ==")
    // ② 20 个线程同时来要
    race { Config.instance }
    println("  创建了 ${Config.created} 次")

    println("\n== 3. 双重检查，可以传参数 ==")
    // ③ 20 个线程同时来要，还带着参数
    race { Database.get("/data/app.db") }
    println("  创建了 ${Database.created} 次，路径 ${Database.get("后面再传也没用了").path}")

    println("\n怎么选：不要参数用 object；要参数用双重检查；大项目用 Hilt 的 @Singleton。")
}
